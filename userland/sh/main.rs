#![no_std]
#![no_main]

//! `/bin/nsh` — True Ring 3 Rust shell for NyxaraOS.
//!
//! Preserves 1:1 visual and feature parity with the original Ring 0 shell
//! while executing inside its own isolated Ring 3 address space via `int 0x80`.

#[path = "../rust/nyxrt.rs"]
pub mod nyxrt;

#[path = "../../rust/src/line_editor.rs"]
mod line_editor;

mod parser;
mod state;

use line_editor::{LineEditor, MAX_LINE_LEN};
use nyxrt::uapi::{
    self, Dirent, ShellEvent, CON_CLEAR, CON_GET_CURSOR, CON_GET_DIMS, CON_PUTCHAR, CON_PUTCHAR_AT,
    CON_SET_COLOR, CON_SET_CURSOR, EVT_CLICK_CELL, EVT_FILL_CMD, EVT_KEY, EVT_RUN_CMD,
};
use nyxrt::{
    chdir, close, console_ctl, dup2, execve_raw, fork, getcwd, getdents, kernel_exec, open, pipe,
    poll_event, stat, waitpid, Args, Env, O_APPEND, O_CREAT, O_RDONLY, O_TRUNC, O_WRONLY,
    STDIN_FILENO, STDOUT_FILENO,
};
use parser::{
    parse_pipeline, split_chains, ChainOp, ChainSegment, Pipeline, RedirectMode, SimpleCmd,
    MAX_CHAINS, MAX_CMD_ARGS, MAX_PIPE_CMDS,
};
use state::{is_valid_var_name, ShellEnv, MAX_ENV};

// Extended keycodes matching hal/keyboard.h
const KEY_UP: u32 = 0x0100;
const KEY_DOWN: u32 = 0x0101;
const KEY_LEFT: u32 = 0x0102;
const KEY_RIGHT: u32 = 0x0103;
const KEY_HOME: u32 = 0x0104;
const KEY_END: u32 = 0x0105;
const KEY_PAGE_UP: u32 = 0x0106;
const KEY_PAGE_DOWN: u32 = 0x0107;
const KEY_DELETE: u32 = 0x0109;
const KEY_CTRL_LEFT: u32 = 0x010A;
const KEY_CTRL_RIGHT: u32 = 0x010B;
const KEY_ALT_DELETE: u32 = 0x010C;
const KEY_ALT_BACKSPACE: u32 = 0x010D;
const KEY_SHIFT_LEFT: u32 = 0x010E;
const KEY_SHIFT_RIGHT: u32 = 0x010F;
const KEY_SHIFT_HOME: u32 = 0x0110;
const KEY_SHIFT_END: u32 = 0x0111;
const KEY_SHIFT_TAB: u32 = 0x0112;

const KEY_CTRL_A: u32 = 0x0001;
const KEY_CTRL_C: u32 = 0x0003;
const KEY_CTRL_D: u32 = 0x0004;
const KEY_CTRL_E: u32 = 0x0005;
const KEY_BACKSPACE: u32 = 0x0008;
const KEY_TAB: u32 = 0x0009;
const KEY_ENTER: u32 = 0x000A;
const KEY_CTRL_K: u32 = 0x000B;
const KEY_CTRL_L: u32 = 0x000C;
const KEY_RETURN: u32 = 0x000D;
const KEY_CTRL_R: u32 = 0x0012;
const KEY_CTRL_U: u32 = 0x0015;
const KEY_CTRL_W: u32 = 0x0017;
const KEY_DEL_CHAR: u32 = 0x007F;

// VGA 4-bit color constants matching rust/src/vga.rs
const COLOR_BLACK: u32 = 0;
const COLOR_LIGHT_GRAY: u32 = 7;
const COLOR_DARK_GRAY: u32 = 8;
const COLOR_LIGHT_GREEN: u32 = 10;
const COLOR_LIGHT_CYAN: u32 = 11;
const COLOR_LIGHT_RED: u32 = 12;
const COLOR_WHITE: u32 = 15;

const HISTORY_CAPACITY: usize = 16;
const HISTORY_FILE: &str = "/.nyxara_history";

const MAX_COMP_CANDIDATES: usize = 64;
const MAX_COMP_NAME: usize = 64;
const MAX_DIRENTS: usize = 64;

const OS_NAME: &str = "NyxaraOS";
const OS_UNAME_ALL: &str = "NyxaraOS 1.6.0-hybrid #1 SMP i686 GNU/Linux-compat Nyxara";

static BUILTIN_COMPLETIONS: &[&str] = &[
    "help",
    "clear",
    "about",
    "version",
    "sysinfo",
    "free",
    "meminfo",
    "uptime",
    "pwd",
    "cd",
    "mkdir",
    "ls",
    "rm",
    "rmdir",
    "cp",
    "mv",
    "stat",
    "cat",
    "touch",
    "write",
    "syscall",
    "echo",
    "color",
    "calc",
    "ifconfig",
    "netinfo",
    "dhcp",
    "dns",
    "nslookup",
    "ping",
    "arp",
    "netstat",
    "curl",
    "fetch",
    "httpd",
    "nc",
    "date",
    "time",
    "mway",
    "vmm",
    "panic",
    "reboot",
    "lalaufetch",
    "mouse",
    "lspci",
    "drivers",
    "e1000",
    "ahci",
    "sb16",
    "paint",
    "canvas",
    "hex",
    "uname",
    "whoami",
    "hostname",
    "motd",
    "sudo",
    "run",
    "hello",
    "ps",
    "yield",
    "sleep",
    "exit",
    "quit",
    "env",
    "export",
    "unset",
    "alias",
    "unalias",
    "grep",
    "head",
    "tail",
    "wc",
    "sort",
    "uniq",
    "tee",
    "test",
    "true",
    "false",
];

// Commands handled in kernel space via SYS_KERNEL_EXEC for 1:1 parity with Ring 0
// (hardware drivers, rich-canvas cards, network stack, NyxFS/VFS tools, filters).
static KERNEL_HOSTED_CMDS: &[&str] = &[
    "test",
    "[",
    "grep",
    "head",
    "tail",
    "wc",
    "sort",
    "uniq",
    "tee",
    "sysinfo",
    "free",
    "meminfo",
    "uptime",
    "vmm",
    "syscall",
    "panic",
    "reboot",
    "run",
    "sleep",
    "date",
    "time",
    "mkdir",
    "ls",
    "rm",
    "rmdir",
    "cp",
    "mv",
    "stat",
    "cat",
    "touch",
    "write",
    "ifconfig",
    "netinfo",
    "dhcp",
    "dns",
    "nslookup",
    "ping",
    "arp",
    "netstat",
    "curl",
    "fetch",
    "httpd",
    "nc",
    "help",
    "clear",
    "about",
    "version",
    "echo",
    "color",
    "calc",
    "lalaufetch",
    "mway",
    "mouse",
    "lspci",
    "drivers",
    "e1000",
    "ahci",
    "sb16",
    "paint",
    "canvas",
    "hex",
    "ps",
    "yield",
    "motd",
];

struct History {
    entries: [[u8; MAX_LINE_LEN]; HISTORY_CAPACITY],
    lens: [usize; HISTORY_CAPACITY],
    count: usize,
}

impl History {
    const fn new() -> Self {
        Self {
            entries: [[0; MAX_LINE_LEN]; HISTORY_CAPACITY],
            lens: [0; HISTORY_CAPACITY],
            count: 0,
        }
    }

    fn load(&mut self) {
        self.count = 0;
        let Ok(fd) = open(HISTORY_FILE, O_RDONLY) else {
            return;
        };
        let mut buf = [0u8; 4096];
        let mut total = 0usize;
        while total < buf.len() {
            match fd.read(&mut buf[total..]) {
                Ok(0) | Err(_) => break,
                Ok(n) => total += n,
            }
        }
        let mut start = 0usize;
        for end in 0..=total {
            if end == total || buf[end] == b'\n' {
                self.push(&buf[start..end]);
                start = end + 1;
            }
        }
    }

    fn save(&self) {
        let mut buf = [0u8; 4096];
        let mut pos = 0usize;
        for i in 0..self.count {
            let len = self.lens[i];
            if pos + len + 1 > buf.len() {
                break;
            }
            buf[pos..pos + len].copy_from_slice(&self.entries[i][..len]);
            pos += len;
            buf[pos] = b'\n';
            pos += 1;
        }
        if let Ok(fd) = open(HISTORY_FILE, O_WRONLY | O_CREAT | O_TRUNC) {
            let _ = fd.write_all(&buf[..pos]);
        }
    }

    fn push(&mut self, cmd: &[u8]) -> bool {
        let len = cmd.len().min(MAX_LINE_LEN);
        let cmd = &cmd[..len];
        if cmd.is_empty() {
            return false;
        }
        if self.count > 0 {
            let last = self.count - 1;
            if self.lens[last] == len && &self.entries[last][..len] == cmd {
                return false;
            }
        }
        if self.count < HISTORY_CAPACITY {
            let idx = self.count;
            self.count += 1;
            self.entries[idx][..len].copy_from_slice(cmd);
            self.lens[idx] = len;
        } else {
            for i in 0..HISTORY_CAPACITY - 1 {
                self.entries[i] = self.entries[i + 1];
                self.lens[i] = self.lens[i + 1];
            }
            let idx = HISTORY_CAPACITY - 1;
            self.entries[idx][..len].copy_from_slice(cmd);
            self.lens[idx] = len;
        }
        true
    }

    fn get(&self, idx: usize) -> Option<&[u8]> {
        (idx < self.count).then_some(&self.entries[idx][..self.lens[idx]])
    }
}

struct CompletionState {
    active: bool,
    base: [u8; MAX_LINE_LEN],
    base_len: usize,
    token_start: usize,
    candidates: [[u8; MAX_COMP_NAME]; MAX_COMP_CANDIDATES],
    lens: [usize; MAX_COMP_CANDIDATES],
    count: usize,
    next: usize,
}

impl CompletionState {
    const fn new() -> Self {
        Self {
            active: false,
            base: [0; MAX_LINE_LEN],
            base_len: 0,
            token_start: 0,
            candidates: [[0; MAX_COMP_NAME]; MAX_COMP_CANDIDATES],
            lens: [0; MAX_COMP_CANDIDATES],
            count: 0,
            next: 0,
        }
    }

    fn clear(&mut self) {
        self.active = false;
        self.count = 0;
        self.next = 0;
    }

    fn add_unique(&mut self, name: &[u8]) {
        if self.count >= MAX_COMP_CANDIDATES || name.len() > MAX_COMP_NAME {
            return;
        }
        for i in 0..self.count {
            if self.lens[i] == name.len() && &self.candidates[i][..self.lens[i]] == name {
                return;
            }
        }
        let idx = self.count;
        self.candidates[idx][..name.len()].copy_from_slice(name);
        self.lens[idx] = name.len();
        self.count += 1;
    }

    fn get(&self, idx: usize) -> &[u8] {
        &self.candidates[idx][..self.lens[idx]]
    }
}

struct ReverseSearchState {
    active: bool,
    query: [u8; MAX_LINE_LEN],
    query_len: usize,
    next_index: Option<usize>,
}

impl ReverseSearchState {
    const fn new() -> Self {
        Self {
            active: false,
            query: [0; MAX_LINE_LEN],
            query_len: 0,
            next_index: None,
        }
    }

    fn clear(&mut self) {
        self.active = false;
        self.next_index = None;
    }
}

// Large state structs live in `.bss` (zero Ring 3 stack pressure).
static mut SHELL_ENV: ShellEnv = ShellEnv::new();
static mut HISTORY: History = History::new();
static mut EDITOR: LineEditor = LineEditor::new();
static mut DRAFT: LineEditor = LineEditor::new();
static mut COMPLETION: CompletionState = CompletionState::new();
static mut RSEARCH: ReverseSearchState = ReverseSearchState::new();
static mut PIPELINE: Pipeline = Pipeline::empty();
static mut DIRENTS: [Dirent; MAX_DIRENTS] = [Dirent::empty(); MAX_DIRENTS];
static mut EVENT_BUF: ShellEvent = ShellEvent::empty();
static mut ENV_ARENA: [u8; 2048] = [0; 2048];
static mut ENV_PTRS: [*const u8; MAX_ENV + 1] = [core::ptr::null(); MAX_ENV + 1];

#[inline]
fn env_mut() -> &'static mut ShellEnv {
    unsafe { &mut *core::ptr::addr_of_mut!(SHELL_ENV) }
}

#[inline]
fn history_mut() -> &'static mut History {
    unsafe { &mut *core::ptr::addr_of_mut!(HISTORY) }
}

#[inline]
fn editor_mut() -> &'static mut LineEditor {
    unsafe { &mut *core::ptr::addr_of_mut!(EDITOR) }
}

#[inline]
fn draft_mut() -> &'static mut LineEditor {
    unsafe { &mut *core::ptr::addr_of_mut!(DRAFT) }
}

#[inline]
fn completion_mut() -> &'static mut CompletionState {
    unsafe { &mut *core::ptr::addr_of_mut!(COMPLETION) }
}

#[inline]
fn rsearch_mut() -> &'static mut ReverseSearchState {
    unsafe { &mut *core::ptr::addr_of_mut!(RSEARCH) }
}

#[inline]
fn make_attr(fg: u32, bg: u32) -> u32 {
    (fg & 0xF) | ((bg & 0xF) << 4)
}

fn con_set_color(fg: u32, bg: u32) {
    let _ = console_ctl(CON_SET_COLOR, fg, bg);
}

fn con_get_dims() -> (usize, usize) {
    let v = console_ctl(CON_GET_DIMS, 0, 0) as u32;
    ((v & 0xFFFF) as usize, (v >> 16) as usize)
}

fn con_get_cursor() -> (usize, usize) {
    let v = console_ctl(CON_GET_CURSOR, 0, 0) as u32;
    ((v & 0xFFFF) as usize, (v >> 16) as usize)
}

fn con_set_cursor(x: usize, y: usize) {
    let _ = console_ctl(CON_SET_CURSOR, x as u32, y as u32);
}

fn con_putchar(ch: u8) {
    let _ = console_ctl(CON_PUTCHAR, ch as u32, 0);
}

fn con_putchar_at(ch: u8, attr: u32, x: usize, y: usize) {
    let a1 = (ch as u32) | ((attr & 0xFF) << 8);
    let a2 = (x as u32 & 0xFFFF) | ((y as u32 & 0xFFFF) << 16);
    let _ = console_ctl(CON_PUTCHAR_AT, a1, a2);
}

fn print_colored_str(fg: u32, bg: u32, s: &str) {
    con_set_color(fg, bg);
    let _ = nyxrt::write_all(STDOUT_FILENO, s.as_bytes());
    con_set_color(COLOR_LIGHT_GRAY, COLOR_BLACK);
}

fn print_prompt() {
    let env = env_mut();
    let user = env.get_env("USER").unwrap_or("nyxara");
    let host = env.get_env("HOSTNAME").unwrap_or("NyxaraOS");
    let mut cwd_buf = [0u8; 128];
    let cwd = getcwd(&mut cwd_buf).unwrap_or("/");
    let status = env.last_status;

    con_set_color(COLOR_LIGHT_GREEN, COLOR_BLACK);
    print!("{}@{}", user, host);
    con_set_color(COLOR_DARK_GRAY, COLOR_BLACK);
    print!(":");
    con_set_color(COLOR_LIGHT_CYAN, COLOR_BLACK);
    print!("{}", cwd);
    if status != 0 {
        con_set_color(COLOR_LIGHT_RED, COLOR_BLACK);
        print!(" [{}] > ", status);
    } else {
        con_set_color(COLOR_LIGHT_GREEN, COLOR_BLACK);
        print!(" > ");
    }
    con_set_color(COLOR_LIGHT_GRAY, COLOR_BLACK);
}

fn ensure_visible_rows(prompt_x: usize, prompt_y: &mut usize, max_offset: usize) {
    let (cols, rows) = con_get_dims();
    if cols == 0 || rows == 0 {
        return;
    }
    loop {
        let end_row = prompt_y.saturating_add(prompt_x.saturating_add(max_offset) / cols);
        if end_row < rows || *prompt_y == 0 {
            break;
        }
        con_set_cursor(cols - 1, rows - 1);
        con_putchar(b'\n');
        *prompt_y -= 1;
    }
}

fn input_position(prompt_x: usize, prompt_y: usize, offset: usize) -> Option<(usize, usize)> {
    let (cols, rows) = con_get_dims();
    if cols == 0 || rows == 0 {
        return None;
    }
    let absolute = prompt_x.saturating_add(offset);
    let x = absolute % cols;
    let y = prompt_y.saturating_add(absolute / cols);
    (y < rows).then_some((x, y))
}

fn set_input_cursor(prompt_x: usize, prompt_y: usize, offset: usize) {
    if let Some((x, y)) = input_position(prompt_x, prompt_y, offset) {
        con_set_cursor(x, y);
    }
}

fn draw_input_cell(prompt_x: usize, prompt_y: usize, offset: usize, ch: u8) {
    if let Some((x, y)) = input_position(prompt_x, prompt_y, offset) {
        con_putchar_at(ch, make_attr(COLOR_WHITE, COLOR_BLACK), x, y);
    }
}

fn redraw_line(prompt_x: usize, prompt_y: &mut usize, editor: &LineEditor, old_len: usize) {
    let len = editor.len();
    let draw_len = len.max(old_len);
    ensure_visible_rows(prompt_x, prompt_y, draw_len);

    if editor.selection().is_none() && old_len + 1 == len && editor.cursor() == len {
        draw_input_cell(prompt_x, *prompt_y, len - 1, editor.as_bytes()[len - 1]);
        set_input_cursor(prompt_x, *prompt_y, editor.cursor());
        return;
    }
    if editor.selection().is_none() && old_len == len + 1 && editor.cursor() == len {
        draw_input_cell(prompt_x, *prompt_y, len, b' ');
        set_input_cursor(prompt_x, *prompt_y, editor.cursor());
        return;
    }

    let selection = editor.selection();
    for offset in 0..draw_len {
        let Some((x, y)) = input_position(prompt_x, *prompt_y, offset) else {
            break;
        };
        let ch = if offset < len {
            editor.as_bytes()[offset]
        } else {
            b' '
        };
        let selected = selection.is_some_and(|(s, e)| offset >= s && offset < e);
        let attr = if selected {
            make_attr(COLOR_BLACK, COLOR_LIGHT_GRAY)
        } else {
            make_attr(COLOR_WHITE, COLOR_BLACK)
        };
        con_putchar_at(ch, attr, x, y);
    }
    set_input_cursor(prompt_x, *prompt_y, editor.cursor());
}

fn move_input_cursor(
    editor: &mut LineEditor,
    prompt_x: usize,
    prompt_y: &mut usize,
    op: fn(&mut LineEditor),
) {
    let had_sel = editor.selection().is_some();
    op(editor);
    if had_sel {
        redraw_line(prompt_x, prompt_y, editor, editor.len());
    } else {
        set_input_cursor(prompt_x, *prompt_y, editor.cursor());
    }
}

fn replace_completion(editor: &mut LineEditor, base: &[u8], token_start: usize, name: &[u8]) {
    let mut line = [0u8; MAX_LINE_LEN];
    let head = token_start.min(MAX_LINE_LEN);
    line[..head].copy_from_slice(&base[..head]);
    let copy_len = name.len().min(MAX_LINE_LEN.saturating_sub(head));
    line[head..head + copy_len].copy_from_slice(&name[..copy_len]);
    editor.set_line(&line[..head + copy_len]);
}

fn complete_input(editor: &mut LineEditor, state: &mut CompletionState) -> bool {
    if editor.cursor() != editor.len() {
        return false;
    }
    if state.active && state.count > 0 {
        let idx = state.next;
        state.next = (state.next + 1) % state.count;
        let base_len = state.base_len;
        let token_start = state.token_start;
        let mut base = [0u8; MAX_LINE_LEN];
        base[..base_len].copy_from_slice(&state.base[..base_len]);
        replace_completion(editor, &base[..base_len], token_start, state.get(idx));
        return false;
    }

    let bytes = editor.as_bytes();
    let start = bytes
        .iter()
        .rposition(|&b| b == b' ')
        .map_or(0, |idx| idx + 1);
    let prefix = &bytes[start..];

    let is_cmd_pos = if start == 0 {
        true
    } else {
        let before = bytes[..start].trim_ascii_end();
        before.ends_with(b"|") || before.ends_with(b";") || before.ends_with(b"&&")
    };

    state.clear();
    if let Some(var_prefix) = prefix.strip_prefix(b"$") {
        let mut tmp = [0u8; MAX_COMP_NAME];
        env_mut().for_each_env(|k, _| {
            let kb = k.as_bytes();
            if kb.starts_with(var_prefix) && kb.len() > var_prefix.len() && kb.len() + 1 <= tmp.len()
            {
                tmp[0] = b'$';
                tmp[1..1 + kb.len()].copy_from_slice(kb);
                state.add_unique(&tmp[..1 + kb.len()]);
            }
        });
    } else if is_cmd_pos {
        for &name in BUILTIN_COMPLETIONS {
            let nb = name.as_bytes();
            if nb.starts_with(prefix) && nb.len() > prefix.len() {
                state.add_unique(nb);
            }
        }
        env_mut().for_each_alias(|name, _| {
            let nb = name.as_bytes();
            if nb.starts_with(prefix) && nb.len() > prefix.len() {
                state.add_unique(nb);
            }
        });
        let dirents = unsafe { &mut *core::ptr::addr_of_mut!(DIRENTS) };
        if let Ok(n) = getdents("/bin", dirents) {
            for d in &dirents[..n] {
                let nb = &d.d_name[..d.d_name_len as usize];
                if nb.starts_with(prefix) && nb.len() > prefix.len() {
                    state.add_unique(nb);
                }
            }
        }
    } else {
        let dirents = unsafe { &mut *core::ptr::addr_of_mut!(DIRENTS) };
        if let Ok(n) = getdents(".", dirents) {
            for d in &dirents[..n] {
                let nb = &d.d_name[..d.d_name_len as usize];
                if nb.starts_with(prefix) && nb.len() > prefix.len() {
                    state.add_unique(nb);
                }
            }
        }
    }

    match state.count {
        0 => false,
        1 => {
            let mut base = [0u8; MAX_LINE_LEN];
            base[..bytes.len()].copy_from_slice(bytes);
            replace_completion(editor, &base[..bytes.len()], start, state.get(0));
            state.clear();
            false
        }
        _ => {
            state.active = true;
            state.base_len = bytes.len();
            state.base[..bytes.len()].copy_from_slice(bytes);
            state.token_start = start;
            state.next = 0;
            true
        }
    }
}

fn reverse_search_input(
    editor: &mut LineEditor,
    history: &History,
    state: &mut ReverseSearchState,
    prompt_x: usize,
    prompt_y: &mut usize,
) {
    if !state.active {
        let b = editor.as_bytes();
        state.query_len = b.len();
        state.query[..b.len()].copy_from_slice(b);
        state.next_index = history.count.checked_sub(1);
        state.active = true;
    }

    let query = &state.query[..state.query_len];
    let mut idx = state.next_index;
    while let Some(cand_idx) = idx {
        idx = cand_idx.checked_sub(1);
        if let Some(cmd) = history.get(cand_idx) {
            if query.is_empty() || cmd.windows(query.len()).any(|w| w == query) {
                let old_len = editor.len();
                editor.set_line(cmd);
                state.next_index = idx;
                redraw_line(prompt_x, prompt_y, editor, old_len);
                return;
            }
        }
    }
    state.next_index = None;
}

// ---------------------------------------------------------------------------
// Command execution engine (Ring 3 builtins + fork/execve + kernel bridge)
// ---------------------------------------------------------------------------

fn is_kernel_hosted(name: &str) -> bool {
    KERNEL_HOSTED_CMDS.iter().any(|&c| c == name)
}

fn is_parent_builtin(name: &str) -> bool {
    matches!(
        name,
        "true"
            | "false"
            | "cd"
            | "pwd"
            | "env"
            | "export"
            | "unset"
            | "alias"
            | "unalias"
            | "whoami"
            | "hostname"
            | "uname"
            | "exit"
            | "quit"
    )
}

fn cmd_cd(args: &[&str]) -> i32 {
    let mut prev_buf = [0u8; 128];
    let prev = getcwd(&mut prev_buf).unwrap_or("/");
    let mut prev_copy = [0u8; 128];
    let prev_len = prev.len().min(128);
    prev_copy[..prev_len].copy_from_slice(&prev.as_bytes()[..prev_len]);
    let prev_str = core::str::from_utf8(&prev_copy[..prev_len]).unwrap_or("/");

    let mut target_buf = [0u8; 128];
    let target = if args.is_empty() {
        env_mut().get_env("HOME").unwrap_or("/")
    } else if args.len() > 1 {
        print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Usage: ");
        println!("cd <directory>");
        return 1;
    } else if args[0] == "-" {
        if let Some(old) = env_mut().get_env("OLDPWD") {
            let n = old.len().min(target_buf.len());
            target_buf[..n].copy_from_slice(&old.as_bytes()[..n]);
            let s = core::str::from_utf8(&target_buf[..n]).unwrap_or("/");
            println!("{}", s);
            s
        } else {
            print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Error: ");
            println!("OLDPWD not set");
            return 1;
        }
    } else {
        args[0]
    };

    if chdir(target).is_err() {
        print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Error: ");
        println!("Directory '{}' not found", target);
        return 1;
    }
    env_mut().set_env("OLDPWD", prev_str);
    let mut now_buf = [0u8; 128];
    let now = getcwd(&mut now_buf).unwrap_or("/");
    env_mut().set_env("PWD", now);
    0
}

fn run_builtin(name: &str, args: &[&str]) -> i32 {
    match name {
        "true" => 0,
        "false" => 1,
        "pwd" => {
            let mut buf = [0u8; 128];
            println!("{}", getcwd(&mut buf).unwrap_or("/"));
            0
        }
        "cd" => cmd_cd(args),
        "env" => {
            env_mut().for_each_env(|k, v| {
                println!("{}={}", k, v);
            });
            0
        }
        "export" => {
            if args.is_empty() {
                env_mut().for_each_env(|k, v| {
                    println!("export {}=\"{}\"", k, v);
                });
                return 0;
            }
            let mut st = 0;
            for &arg in args {
                if let Some((k, v)) = arg.split_once('=') {
                    if is_valid_var_name(k) {
                        env_mut().set_env(k, v);
                    } else {
                        print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Error: ");
                        println!("export: '{}' is not a valid identifier", k);
                        st = 1;
                    }
                } else if is_valid_var_name(arg) {
                    if env_mut().get_env(arg).is_none() {
                        env_mut().set_env(arg, "");
                    }
                } else {
                    print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Error: ");
                    println!("export: '{}' is not a valid identifier", arg);
                    st = 1;
                }
            }
            st
        }
        "unset" => {
            if args.is_empty() {
                print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Usage: ");
                println!("unset <VAR...>");
                return 1;
            }
            for &k in args {
                env_mut().unset_env(k);
            }
            0
        }
        "alias" => {
            if args.is_empty() {
                env_mut().for_each_alias(|k, v| {
                    println!("alias {}='{}'", k, v);
                });
                return 0;
            }
            let mut st = 0;
            for &arg in args {
                if let Some((k, v)) = arg.split_once('=') {
                    if k.is_empty() || k.contains(char::is_whitespace) {
                        print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Error: ");
                        println!("alias: invalid alias name '{}'", k);
                        st = 1;
                    } else {
                        env_mut().set_alias(k, v);
                    }
                } else if let Some(v) = env_mut().get_alias(arg) {
                    println!("alias {}='{}'", arg, v);
                } else {
                    print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Error: ");
                    println!("alias: {} not found", arg);
                    st = 1;
                }
            }
            st
        }
        "unalias" => {
            if args.is_empty() {
                print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Usage: ");
                println!("unalias <name...> | -a");
                return 1;
            }
            if args.len() == 1 && args[0] == "-a" {
                env_mut().clear_aliases();
                return 0;
            }
            let mut st = 0;
            for &k in args {
                if !env_mut().unset_alias(k) {
                    print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Error: ");
                    println!("unalias: {} not found", k);
                    st = 1;
                }
            }
            st
        }
        "whoami" => {
            println!("{}", env_mut().get_env("USER").unwrap_or("root"));
            0
        }
        "hostname" => {
            println!("{}", env_mut().get_env("HOSTNAME").unwrap_or("nyxara"));
            0
        }
        "uname" => {
            if args.iter().any(|&a| a == "-a") {
                println!("{}", OS_UNAME_ALL);
            } else {
                println!("{}", OS_NAME);
            }
            0
        }
        "exit" | "quit" => {
            println!(
                "Nyxara shell (/bin/nsh) is the Ring 3 login shell. Type 'reboot' to restart."
            );
            0
        }
        _ => 127,
    }
}

fn call_kernel_exec(argv: &[&str]) -> i32 {
    let mut packed = [0u8; 2048];
    let mut pos = 0usize;
    for &arg in argv {
        let b = arg.as_bytes();
        if pos + b.len() + 1 > packed.len() {
            return 1;
        }
        packed[pos..pos + b.len()].copy_from_slice(b);
        pos += b.len();
        packed[pos] = 0;
        pos += 1;
    }
    kernel_exec(argv.len(), &packed[..pos])
}

fn resolve_in_path(name: &str, out: &mut [u8; 128]) -> Option<usize> {
    if name.contains('/') {
        let nb = name.as_bytes();
        if nb.len() >= out.len() {
            return None;
        }
        out[..nb.len()].copy_from_slice(nb);
        out[nb.len()] = 0;
        let path = core::str::from_utf8(&out[..nb.len()]).ok()?;
        let st = stat(path).ok()?;
        return (st.st_type == uapi::ST_TYPE_FILE).then_some(nb.len());
    }

    let path_env = env_mut().get_env("PATH").unwrap_or("/bin");
    for dir in path_env.split(':') {
        if dir.is_empty() {
            continue;
        }
        let d = dir.trim_end_matches('/');
        let db = d.as_bytes();
        let nb = name.as_bytes();
        let need = db.len() + 1 + nb.len();
        if need >= out.len() {
            continue;
        }
        let mut off;
        if db.is_empty() {
            out[0] = b'/';
            off = 1;
        } else {
            out[..db.len()].copy_from_slice(db);
            off = db.len();
            out[off] = b'/';
            off += 1;
        }
        out[off..off + nb.len()].copy_from_slice(nb);
        off += nb.len();
        out[off] = 0;
        let found = {
            let candidate = core::str::from_utf8(&out[..off]).ok()?;
            stat(candidate).is_ok_and(|st| st.st_type == uapi::ST_TYPE_FILE)
        };
        if found {
            return Some(off);
        }
    }
    None
}

fn exec_external_in_current(path: &str, argv: &[&str]) -> ! {
    let mut path_cstr = [0u8; 128];
    let pb = path.as_bytes();
    let plen = pb.len().min(127);
    path_cstr[..plen].copy_from_slice(&pb[..plen]);
    path_cstr[plen] = 0;

    let mut arg_arena = [0u8; 1536];
    let mut arg_ptrs = [core::ptr::null::<u8>(); MAX_CMD_ARGS + 1];
    let mut off = 0usize;
    let mut count = 0usize;
    for &arg in argv {
        if count >= MAX_CMD_ARGS {
            break;
        }
        let ab = arg.as_bytes();
        if off + ab.len() + 1 > arg_arena.len() {
            break;
        }
        let start = off;
        arg_arena[off..off + ab.len()].copy_from_slice(ab);
        off += ab.len();
        arg_arena[off] = 0;
        off += 1;
        arg_ptrs[count] = arg_arena[start..].as_ptr();
        count += 1;
    }
    arg_ptrs[count] = core::ptr::null();

    let env_arena = unsafe { &mut *core::ptr::addr_of_mut!(ENV_ARENA) };
    let env_ptrs = unsafe { &mut *core::ptr::addr_of_mut!(ENV_PTRS) };
    env_mut().build_envp(env_arena, env_ptrs);

    let err = execve_raw(path_cstr.as_ptr(), arg_ptrs.as_ptr(), env_ptrs.as_ptr());
    eprintln!("Error: execve('{}') failed (errno {})", path, -err);
    nyxrt::exit(127);
}

fn extract_argv<'a>(cmd: &SimpleCmd, arena: &'a [u8], out: &mut [&'a str; MAX_CMD_ARGS]) -> usize {
    let mut start = 0usize;
    if cmd.argc > 0 && cmd.args[0].as_str(arena) == "sudo" {
        if cmd.argc < 2 {
            print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Usage: ");
            println!("sudo <command> [args...]");
            return 0;
        }
        start = 1;
    }
    let mut n = 0usize;
    for i in start..cmd.argc {
        out[n] = cmd.args[i].as_str(arena);
        n += 1;
    }
    n
}

fn run_stage_in_child(cmd: &SimpleCmd, arena: &[u8]) -> ! {
    if let Some(in_span) = cmd.stdin_file {
        let in_path = in_span.as_str(arena);
        match open(in_path, O_RDONLY) {
            Ok(fd) => {
                let _ = dup2(fd.as_raw(), STDIN_FILENO);
            }
            Err(_) => {
                print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Error: ");
                println!("Cannot open '{}' for input redirection", in_path);
                nyxrt::exit(1);
            }
        }
    }
    if let Some((mode, out_span)) = cmd.stdout_file {
        let out_path = out_span.as_str(arena);
        let flags = O_WRONLY
            | O_CREAT
            | match mode {
                RedirectMode::Truncate => O_TRUNC,
                RedirectMode::Append => O_APPEND,
            };
        match open(out_path, flags) {
            Ok(fd) => {
                let _ = dup2(fd.as_raw(), STDOUT_FILENO);
            }
            Err(_) => {
                print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Error: ");
                println!("Failed to write to '{}'", out_path);
                nyxrt::exit(1);
            }
        }
    }

    let mut argv = [""; MAX_CMD_ARGS];
    let argc = extract_argv(cmd, arena, &mut argv);
    if argc == 0 {
        nyxrt::exit(1);
    }
    let slice = &argv[..argc];
    let name = slice[0];

    if is_parent_builtin(name) {
        let code = run_builtin(name, &slice[1..]);
        nyxrt::exit(code);
    }
    if !name.contains('/') && is_kernel_hosted(name) {
        let code = call_kernel_exec(slice);
        nyxrt::exit(code);
    }
    let mut path_buf = [0u8; 128];
    if let Some(len) = resolve_in_path(name, &mut path_buf) {
        let path = core::str::from_utf8(&path_buf[..len]).unwrap_or("");
        exec_external_in_current(path, slice);
    }
    print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Error: ");
    println!(
        "Unknown command '{}'. Type 'help' for available commands.",
        name
    );
    nyxrt::exit(127);
}

fn execute_pipeline(pl: &Pipeline) -> i32 {
    if pl.count == 0 {
        return env_mut().last_status;
    }

    // Fast path for a single unredirected command (preserves shell state & avoids extra fork).
    if pl.count == 1 && pl.cmds[0].stdin_file.is_none() && pl.cmds[0].stdout_file.is_none() {
        let mut argv = [""; MAX_CMD_ARGS];
        let argc = extract_argv(&pl.cmds[0], &pl.arena, &mut argv);
        if argc == 0 {
            return 1;
        }
        let slice = &argv[..argc];
        let name = slice[0];

        if is_parent_builtin(name) {
            return run_builtin(name, &slice[1..]);
        }
        if !name.contains('/') && is_kernel_hosted(name) {
            return call_kernel_exec(slice);
        }
        let mut path_buf = [0u8; 128];
        if let Some(len) = resolve_in_path(name, &mut path_buf) {
            let path = core::str::from_utf8(&path_buf[..len]).unwrap_or("");
            return match fork() {
                Ok(0) => exec_external_in_current(path, slice),
                Ok(pid) => {
                    let mut st = 0i32;
                    let _ = waitpid(pid, Some(&mut st));
                    st
                }
                Err(e) => {
                    eprintln!("Error: fork failed (errno {})", -e);
                    1
                }
            };
        }
        print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Error: ");
        println!(
            "Unknown command '{}'. Type 'help' for available commands.",
            name
        );
        return 127;
    }

    // Multi-stage pipeline or redirected command: real Ring 3 pipe() + fork() + dup2() + waitpid().
    let mut prev_read: i32 = -1;
    let mut pids = [0i32; MAX_PIPE_CMDS];
    let mut spawned = 0usize;

    for i in 0..pl.count {
        let is_last = i + 1 == pl.count;
        let (next_read, next_write) = if !is_last {
            match pipe() {
                Ok((r, w)) => {
                    let rr = r.as_raw();
                    let ww = w.as_raw();
                    core::mem::forget(r);
                    core::mem::forget(w);
                    (rr, ww)
                }
                Err(e) => {
                    if prev_read >= 0 {
                        let _ = close(prev_read);
                    }
                    eprintln!("Error: pipe failed (errno {})", -e);
                    return 1;
                }
            }
        } else {
            (-1, -1)
        };

        match fork() {
            Ok(0) => {
                if prev_read >= 0 {
                    let _ = dup2(prev_read, STDIN_FILENO);
                    let _ = close(prev_read);
                }
                if next_write >= 0 {
                    let _ = dup2(next_write, STDOUT_FILENO);
                    let _ = close(next_write);
                }
                if next_read >= 0 {
                    let _ = close(next_read);
                }
                run_stage_in_child(&pl.cmds[i], &pl.arena);
            }
            Ok(pid) => {
                pids[spawned] = pid;
                spawned += 1;
                if prev_read >= 0 {
                    let _ = close(prev_read);
                }
                if next_write >= 0 {
                    let _ = close(next_write);
                }
                prev_read = next_read;
            }
            Err(e) => {
                if prev_read >= 0 {
                    let _ = close(prev_read);
                }
                if next_read >= 0 {
                    let _ = close(next_read);
                }
                if next_write >= 0 {
                    let _ = close(next_write);
                }
                eprintln!("Error: fork failed (errno {})", -e);
                break;
            }
        }
    }

    if prev_read >= 0 {
        let _ = close(prev_read);
    }

    let mut last_code = 0i32;
    for i in 0..spawned {
        let mut st = 0i32;
        if waitpid(pids[i], Some(&mut st)).is_ok() {
            last_code = st;
        }
    }
    last_code
}

fn handle_command_line(line: &[u8]) -> i32 {
    let mut segs = [ChainSegment {
        op: ChainOp::Always,
        start: 0,
        end: 0,
    }; MAX_CHAINS];
    let count = match split_chains(line, &mut segs) {
        Ok(n) => n,
        Err(msg) => {
            print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Shell error: ");
            println!("{}", msg);
            env_mut().last_status = 2;
            return 2;
        }
    };
    if count == 0 {
        return env_mut().last_status;
    }

    let mut status = env_mut().last_status;
    let pl = unsafe { &mut *core::ptr::addr_of_mut!(PIPELINE) };

    for seg in &segs[..count] {
        let should_run = match seg.op {
            ChainOp::Always => true,
            ChainOp::And => status == 0,
            ChainOp::Or => status != 0,
        };
        if !should_run {
            continue;
        }
        if let Err(msg) = parse_pipeline(&line[seg.start..seg.end], seg.op, env_mut(), pl) {
            print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "Shell error: ");
            println!("{}", msg);
            status = 2;
            env_mut().last_status = status;
            continue;
        }
        status = execute_pipeline(pl);
        env_mut().last_status = status;
    }
    status
}

fn main(mut args: Args, env: Env) -> i32 {
    let sh_env = env_mut();
    sh_env.init_defaults();
    for entry in env {
        if let Some((k, v)) = entry.split_once('=') {
            sh_env.set_env(k, v);
        }
    }
    let mut cwd_buf = [0u8; 128];
    if let Ok(cwd) = getcwd(&mut cwd_buf) {
        sh_env.set_env("PWD", cwd);
    }

    // Support non-interactive `nsh -c <command>`
    let _prog = args.next();
    if let Some(flag) = args.next() {
        if flag == "-c" {
            if let Some(cmd) = args.next() {
                return handle_command_line(cmd.as_bytes());
            }
            eprintln!("nsh: -c requires an argument");
            return 2;
        }
    }

    let history = history_mut();
    history.load();
    let editor = editor_mut();
    let draft = draft_mut();
    let completion = completion_mut();
    let rsearch = rsearch_mut();
    let ev = unsafe { &mut *core::ptr::addr_of_mut!(EVENT_BUF) };

    let mut history_index: Option<usize> = None;

    print_prompt();
    let (mut prompt_x, mut prompt_y) = con_get_cursor();

    loop {
        if poll_event(ev).is_err() {
            continue;
        }

        match ev.kind {
            EVT_RUN_CMD => {
                let len = (ev.data_len as usize).min(ev.data.len());
                let mut cmd_copy = [0u8; 256];
                cmd_copy[..len].copy_from_slice(&ev.data[..len]);
                set_input_cursor(prompt_x, prompt_y, editor.len());
                println!();
                print_colored_str(COLOR_DARK_GRAY, COLOR_BLACK, "[canvas] ");
                if let Ok(cmd_str) = core::str::from_utf8(&cmd_copy[..len]) {
                    print_colored_str(COLOR_LIGHT_CYAN, COLOR_BLACK, cmd_str);
                }
                println!();
                if history.push(&cmd_copy[..len]) {
                    history.save();
                }
                handle_command_line(&cmd_copy[..len]);
                editor.clear();
                history_index = None;
                completion.clear();
                rsearch.clear();
                print_prompt();
                (prompt_x, prompt_y) = con_get_cursor();
            }

            EVT_FILL_CMD => {
                let len = (ev.data_len as usize).min(ev.data.len());
                let old_len = editor.len();
                editor.set_line(&ev.data[..len]);
                completion.clear();
                rsearch.clear();
                redraw_line(prompt_x, &mut prompt_y, editor, old_len);
            }

            EVT_CLICK_CELL => {
                let cx = (ev.code & 0xFFFF) as usize;
                let cy = (ev.code >> 16) as usize;
                let (cols, _) = con_get_dims();
                if cols > 0 && cy >= prompt_y {
                    let cell_abs = (cy - prompt_y) * cols + cx;
                    if cell_abs >= prompt_x && cell_abs <= prompt_x + editor.len() {
                        let target = cell_abs - prompt_x;
                        let had_sel = editor.selection().is_some();
                        editor.set_cursor(target);
                        if had_sel {
                            redraw_line(prompt_x, &mut prompt_y, editor, editor.len());
                        } else {
                            set_input_cursor(prompt_x, prompt_y, editor.cursor());
                        }
                    }
                }
            }

            EVT_KEY => {
                let key = ev.code;
                if key != KEY_TAB {
                    completion.clear();
                }
                if key != KEY_CTRL_R {
                    rsearch.clear();
                }

                match key {
                    KEY_ENTER | KEY_RETURN => {
                        set_input_cursor(prompt_x, prompt_y, editor.len());
                        println!();
                        if !editor.as_bytes().is_empty() {
                            let cmd_len = editor.len();
                            let mut cmd_copy = [0u8; MAX_LINE_LEN];
                            cmd_copy[..cmd_len].copy_from_slice(editor.as_bytes());
                            if history.push(&cmd_copy[..cmd_len]) {
                                history.save();
                            }
                            handle_command_line(&cmd_copy[..cmd_len]);
                        }
                        editor.clear();
                        history_index = None;
                        print_prompt();
                        (prompt_x, prompt_y) = con_get_cursor();
                    }

                    KEY_CTRL_C => {
                        set_input_cursor(prompt_x, prompt_y, editor.len());
                        print_colored_str(COLOR_LIGHT_RED, COLOR_BLACK, "^C\n");
                        editor.clear();
                        history_index = None;
                        print_prompt();
                        (prompt_x, prompt_y) = con_get_cursor();
                    }

                    KEY_CTRL_R => {
                        reverse_search_input(editor, history, rsearch, prompt_x, &mut prompt_y);
                    }

                    KEY_CTRL_L => {
                        let _ = console_ctl(CON_CLEAR, 0, 0);
                        print_prompt();
                        (prompt_x, prompt_y) = con_get_cursor();
                        redraw_line(prompt_x, &mut prompt_y, editor, 0);
                    }

                    KEY_LEFT => move_input_cursor(editor, prompt_x, &mut prompt_y, LineEditor::move_left),
                    KEY_RIGHT => move_input_cursor(editor, prompt_x, &mut prompt_y, LineEditor::move_right),
                    KEY_SHIFT_LEFT => {
                        editor.extend_left();
                        redraw_line(prompt_x, &mut prompt_y, editor, editor.len());
                    }
                    KEY_SHIFT_RIGHT => {
                        editor.extend_right();
                        redraw_line(prompt_x, &mut prompt_y, editor, editor.len());
                    }
                    KEY_SHIFT_HOME => {
                        editor.extend_home();
                        redraw_line(prompt_x, &mut prompt_y, editor, editor.len());
                    }
                    KEY_SHIFT_END => {
                        editor.extend_end();
                        redraw_line(prompt_x, &mut prompt_y, editor, editor.len());
                    }

                    KEY_CTRL_LEFT => move_input_cursor(
                        editor,
                        prompt_x,
                        &mut prompt_y,
                        LineEditor::move_word_left,
                    ),
                    KEY_CTRL_RIGHT => move_input_cursor(
                        editor,
                        prompt_x,
                        &mut prompt_y,
                        LineEditor::move_word_right,
                    ),
                    KEY_HOME | KEY_CTRL_A => {
                        move_input_cursor(editor, prompt_x, &mut prompt_y, LineEditor::move_home)
                    }
                    KEY_END | KEY_CTRL_E => {
                        move_input_cursor(editor, prompt_x, &mut prompt_y, LineEditor::move_end)
                    }

                    KEY_UP => {
                        if history.count > 0 {
                            let next = match history_index {
                                None => {
                                    *draft = editor.clone();
                                    history.count - 1
                                }
                                Some(idx) if idx > 0 => idx - 1,
                                Some(idx) => idx,
                            };
                            history_index = Some(next);
                            if let Some(cmd) = history.get(next) {
                                let old_len = editor.len();
                                editor.set_line(cmd);
                                redraw_line(prompt_x, &mut prompt_y, editor, old_len);
                            }
                        }
                    }
                    KEY_DOWN => {
                        if let Some(idx) = history_index {
                            if idx + 1 < history.count {
                                let next = idx + 1;
                                history_index = Some(next);
                                if let Some(cmd) = history.get(next) {
                                    let old_len = editor.len();
                                    editor.set_line(cmd);
                                    redraw_line(prompt_x, &mut prompt_y, editor, old_len);
                                }
                            } else {
                                history_index = None;
                                let old_len = editor.len();
                                *editor = draft.clone();
                                redraw_line(prompt_x, &mut prompt_y, editor, old_len);
                            }
                        }
                    }
                    KEY_PAGE_UP => {
                        if history.count > 0 {
                            if history_index.is_none() {
                                *draft = editor.clone();
                            }
                            history_index = Some(0);
                            if let Some(cmd) = history.get(0) {
                                let old_len = editor.len();
                                editor.set_line(cmd);
                                redraw_line(prompt_x, &mut prompt_y, editor, old_len);
                            }
                        }
                    }
                    KEY_PAGE_DOWN => {
                        if history_index.is_some() {
                            history_index = None;
                            let old_len = editor.len();
                            *editor = draft.clone();
                            redraw_line(prompt_x, &mut prompt_y, editor, old_len);
                        }
                    }

                    KEY_BACKSPACE | KEY_DEL_CHAR => {
                        let old_len = editor.len();
                        editor.backspace();
                        redraw_line(prompt_x, &mut prompt_y, editor, old_len);
                    }
                    KEY_DELETE | KEY_CTRL_D => {
                        let old_len = editor.len();
                        editor.delete_char();
                        redraw_line(prompt_x, &mut prompt_y, editor, old_len);
                    }
                    KEY_ALT_BACKSPACE | KEY_CTRL_W => {
                        let old_len = editor.len();
                        editor.delete_word_backward();
                        redraw_line(prompt_x, &mut prompt_y, editor, old_len);
                    }
                    KEY_ALT_DELETE => {
                        let old_len = editor.len();
                        editor.delete_word_forward();
                        redraw_line(prompt_x, &mut prompt_y, editor, old_len);
                    }
                    KEY_CTRL_U => {
                        let old_len = editor.len();
                        editor.clear();
                        redraw_line(prompt_x, &mut prompt_y, editor, old_len);
                    }
                    KEY_CTRL_K => {
                        let old_len = editor.len();
                        editor.kill_to_end();
                        redraw_line(prompt_x, &mut prompt_y, editor, old_len);
                    }

                    KEY_SHIFT_TAB => {
                        editor.clear_selection();
                        redraw_line(prompt_x, &mut prompt_y, editor, editor.len());
                    }
                    KEY_TAB => {
                        let old_len = editor.len();
                        editor.delete_selection();
                        if complete_input(editor, completion) {
                            set_input_cursor(prompt_x, prompt_y, editor.len());
                            println!();
                            for i in 0..completion.count {
                                if let Ok(s) = core::str::from_utf8(completion.get(i)) {
                                    println!("{}", s);
                                }
                            }
                            print_prompt();
                            (prompt_x, prompt_y) = con_get_cursor();
                        }
                        redraw_line(prompt_x, &mut prompt_y, editor, old_len);
                    }

                    ascii if (32..=126).contains(&ascii) => {
                        let old_len = editor.len();
                        editor.insert(ascii as u8);
                        redraw_line(prompt_x, &mut prompt_y, editor, old_len);
                    }
                    _ => {}
                }
            }

            _ => {}
        }
    }
}

entry!(main);
