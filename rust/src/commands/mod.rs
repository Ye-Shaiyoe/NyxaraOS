pub mod drivers;
pub mod filters;
pub mod fs;
pub mod net;
pub mod sys;
pub mod utils;

use crate::shell_lang::{
    is_valid_var_name, ChainOp, Pipeline, RedirectMode, ShellState, SimpleCommand,
};
use crate::vga::{self, Color};
use crate::{logln, print, print_colored, println};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::UnsafeCell;

struct SafeShellState(UnsafeCell<Option<ShellState>>);
unsafe impl Sync for SafeShellState {}

struct SafePipeStdin(UnsafeCell<Option<(Vec<u8>, usize)>>);
unsafe impl Sync for SafePipeStdin {}

static SHELL_STATE: SafeShellState = SafeShellState(UnsafeCell::new(None));
static PIPE_STDIN: SafePipeStdin = SafePipeStdin(UnsafeCell::new(None));

fn with_shell_state<F, R>(f: F) -> R
where
    F: FnOnce(&mut ShellState) -> R,
{
    unsafe {
        let slot = &mut *SHELL_STATE.0.get();
        if slot.is_none() {
            *slot = Some(ShellState::new());
        }
        f(slot.as_mut().expect("shell state initialized"))
    }
}

pub fn init_shell() {
    let cwd = crate::vfs::current_dir();
    crate::process::set_current_cwd(&cwd);
    with_shell_state(|state| {
        state.set_env("PWD", &cwd);
    });
}

pub fn last_status() -> i32 {
    with_shell_state(|state| state.last_status())
}

pub fn get_env(key: &str) -> Option<&'static str> {
    unsafe {
        let slot = &*SHELL_STATE.0.get();
        slot.as_ref().and_then(|s| s.get_env(key))
    }
}

pub fn set_env(key: &str, val: &str) {
    with_shell_state(|state| state.set_env(key, val));
}

pub fn env_names() -> Vec<String> {
    with_shell_state(|state| state.env_entries().map(|(k, _)| k.clone()).collect())
}

pub fn env_strings() -> Vec<String> {
    with_shell_state(|state| {
        state
            .env_entries()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect()
    })
}

pub fn alias_names() -> Vec<String> {
    with_shell_state(|state| state.alias_entries().map(|(k, _)| k.clone()).collect())
}

pub fn has_pipe_stdin() -> bool {
    unsafe { (*PIPE_STDIN.0.get()).is_some() }
}

pub fn read_pipe_stdin(buf: &mut [u8]) -> usize {
    unsafe {
        let slot = &mut *PIPE_STDIN.0.get();
        let Some((data, offset)) = slot.as_mut() else {
            return 0;
        };
        if *offset >= data.len() {
            return 0;
        }
        let avail = data.len() - *offset;
        let to_copy = avail.min(buf.len());
        buf[..to_copy].copy_from_slice(&data[*offset..*offset + to_copy]);
        *offset += to_copy;
        to_copy
    }
}

pub fn take_pipe_stdin() -> Vec<u8> {
    unsafe {
        let slot = &mut *PIPE_STDIN.0.get();
        match slot.take() {
            Some((data, offset)) => {
                if offset >= data.len() {
                    Vec::new()
                } else {
                    data[offset..].to_vec()
                }
            }
            None => Vec::new(),
        }
    }
}

pub fn set_pipe_stdin(data: Option<Vec<u8>>) {
    unsafe {
        *PIPE_STDIN.0.get() = data.map(|d| (d, 0));
    }
}

/// Execute a single already-parsed command directly (used by Ring 3 shell syscall bridge).
pub fn execute_direct_argv(argv: &[String]) -> i32 {
    if argv.is_empty() {
        return last_status();
    }
    let cmd = SimpleCommand {
        args: argv.to_vec(),
        stdin_file: None,
        stdout_redirect: None,
    };
    let status = execute_simple_command(&cmd);
    with_shell_state(|state| state.set_status(status));
    status
}

/// Parse and execute a shell command line supporting quotes, variables,
/// aliases, pipelines (`|`), redirections (`>`, `>>`, `<`), and chaining (`;`, `&&`, `||`).
pub fn handle_command(cmd: &str) -> i32 {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return last_status();
    }

    logln!("[Nyxara Shell] Executing command: '{}'", trimmed);

    let cwd = crate::vfs::current_dir();
    let segments = with_shell_state(|state| {
        state.set_env("PWD", &cwd);
        state.split_chained_sources(trimmed)
    });

    let segments = match segments {
        Ok(list) => list,
        Err(err) => {
            print_colored!(Color::LightRed, Color::Black, "Shell error: ");
            println!("{}", err);
            with_shell_state(|state| state.set_status(2));
            return 2;
        }
    };

    if segments.is_empty() {
        return last_status();
    }

    let mut status = last_status();
    for (op, raw_seg) in segments {
        let should_run = match op {
            ChainOp::Always => true,
            ChainOp::And => status == 0,
            ChainOp::Or => status != 0,
        };
        if should_run {
            let parsed = with_shell_state(|state| state.parse_command_line(&raw_seg));
            let pipelines = match parsed {
                Ok(list) => list,
                Err(err) => {
                    print_colored!(Color::LightRed, Color::Black, "Shell error: ");
                    println!("{}", err);
                    status = 2;
                    with_shell_state(|state| state.set_status(status));
                    continue;
                }
            };
            for item in pipelines {
                let inner_run = match item.op {
                    ChainOp::Always => true,
                    ChainOp::And => status == 0,
                    ChainOp::Or => status != 0,
                };
                if inner_run {
                    status = execute_pipeline(&item.pipeline);
                    with_shell_state(|state| state.set_status(status));
                }
            }
        }
    }

    status
}

fn execute_pipeline(pipeline: &Pipeline) -> i32 {
    let count = pipeline.commands.len();
    let mut pipe_data: Option<Vec<u8>> = None;
    let mut status = 0;

    for (idx, cmd) in pipeline.commands.iter().enumerate() {
        let is_last = idx + 1 == count;

        if let Some(ref in_path) = cmd.stdin_file {
            let Some(data) = crate::vfs::read_file(in_path) else {
                set_pipe_stdin(None);
                print_colored!(Color::LightRed, Color::Black, "Error: ");
                println!("Cannot open '{}' for input redirection", in_path);
                return 1;
            };
            set_pipe_stdin(Some(data));
        } else {
            set_pipe_stdin(pipe_data.take());
        }

        let need_capture = !is_last || cmd.stdout_redirect.is_some();
        if need_capture {
            vga::begin_capture();
        }

        status = execute_simple_command(cmd);

        let captured = if need_capture {
            Some(vga::end_capture())
        } else {
            None
        };
        set_pipe_stdin(None);

        if let Some((mode, ref out_path)) = cmd.stdout_redirect {
            let payload = captured.unwrap_or_default();
            let final_bytes = match mode {
                RedirectMode::Truncate => payload,
                RedirectMode::Append => {
                    let mut existing = crate::vfs::read_file(out_path).unwrap_or_default();
                    existing.extend_from_slice(&payload);
                    existing
                }
            };
            if crate::vfs::write_file(out_path, &final_bytes).is_err() {
                print_colored!(Color::LightRed, Color::Black, "Error: ");
                println!("Failed to write to '{}'", out_path);
                return 1;
            }
            if !is_last {
                pipe_data = Some(Vec::new());
            }
        } else if !is_last {
            pipe_data = captured;
        }
    }

    status
}

fn execute_simple_command(cmd: &SimpleCommand) -> i32 {
    if cmd.args.is_empty() {
        return 0;
    }

    let mut slice: &[String] = &cmd.args;
    if slice[0] == "sudo" {
        if slice.len() < 2 {
            print_colored!(Color::LightRed, Color::Black, "Usage: ");
            println!("sudo <command> [args...]");
            return 1;
        }
        slice = &slice[1..];
    }

    let command = slice[0].as_str();
    let argv = &slice[1..];
    let joined_args = argv.join(" ");
    let args = joined_args.as_str();

    match command {
        "true" => 0,
        "false" => 1,
        "test" => filters::cmd_test(argv, false),
        "[" => filters::cmd_test(argv, true),

        "env" => cmd_env(),
        "export" => cmd_export(argv),
        "unset" => cmd_unset(argv),
        "alias" => cmd_alias(argv),
        "unalias" => cmd_unalias(argv),

        "grep" => filters::cmd_grep(argv),
        "head" => filters::cmd_head(argv),
        "tail" => filters::cmd_tail(argv),
        "wc" => filters::cmd_wc(argv),
        "sort" => filters::cmd_sort(argv),
        "uniq" => filters::cmd_uniq(argv),
        "tee" => filters::cmd_tee(argv),

        "lspci" => drivers::cmd_lspci(),
        "drivers" => drivers::cmd_drivers(),
        "e1000" => drivers::cmd_e1000(),
        "ahci" => drivers::cmd_ahci(argv),
        "sb16" => drivers::cmd_sb16(argv),

        "sysinfo" => {
            sys::cmd_sysinfo();
            0
        }
        "free" | "meminfo" => {
            sys::cmd_free();
            0
        }
        "uptime" => {
            sys::cmd_uptime();
            0
        }
        "vmm" => {
            sys::cmd_vmm(args);
            0
        }
        "syscall" => {
            sys::cmd_syscall_test();
            0
        }
        "panic" => {
            sys::cmd_panic(args);
            0
        }
        "reboot" => {
            sys::cmd_reboot();
            0
        }
        "run" => sys::cmd_run(argv),
        "sleep" => sys::cmd_sleep(args),
        "date" => {
            sys::cmd_date();
            0
        }
        "time" => {
            sys::cmd_time();
            0
        }

        "pwd" => fs::cmd_pwd(),
        "cd" => fs::cmd_cd(argv),
        "mkdir" => fs::cmd_mkdir(argv),
        "ls" => fs::cmd_ls(argv),
        "rm" => fs::cmd_rm(argv),
        "rmdir" => fs::cmd_rmdir(argv),
        "cp" => fs::cmd_cp(argv),
        "mv" => fs::cmd_mv(argv),
        "stat" => fs::cmd_stat(argv),
        "cat" => fs::cmd_cat(argv),
        "touch" => fs::cmd_touch(argv),
        "write" => fs::cmd_write(argv),

        "ifconfig" | "netinfo" => {
            net::cmd_ifconfig(args);
            0
        }
        "dhcp" => {
            net::cmd_dhcp();
            0
        }
        "dns" | "nslookup" => {
            net::cmd_dns(args);
            0
        }
        "ping" => {
            net::cmd_ping(args);
            0
        }
        "arp" => {
            net::cmd_arp(args);
            0
        }
        "netstat" => {
            net::cmd_netstat();
            0
        }
        "curl" | "fetch" => {
            net::cmd_curl(args);
            0
        }
        "httpd" => {
            net::cmd_httpd(args);
            0
        }
        "nc" => {
            net::cmd_nc(args);
            0
        }

        "help" => {
            utils::cmd_help();
            0
        }
        "clear" => {
            utils::cmd_clear();
            0
        }
        "about" | "version" => {
            utils::cmd_about();
            0
        }
        "echo" => utils::cmd_echo(argv),
        "color" => utils::cmd_color(args),
        "calc" => utils::cmd_calc(args),
        "lalaufetch" => {
            utils::cmd_lalaufetch();
            0
        }
        "mway" => {
            utils::cmd_mway(args);
            0
        }
        "mouse" => {
            utils::cmd_mouse(args);
            0
        }
        "paint" => {
            utils::cmd_paint();
            0
        }
        "canvas" => crate::canvas::cmd_canvas(argv),
        "hex" => crate::canvas::cmd_hex(argv),

        "ps" => cmd_ps(),
        "yield" => {
            crate::process::yield_now();
            0
        }

        "uname" => {
            if argv.iter().any(|a| a == "-a") {
                println!("{}", crate::identity::OS_UNAME_ALL);
            } else {
                println!("{}", crate::identity::OS_NAME);
            }
            0
        }
        "whoami" => {
            println!("{}", get_env("USER").unwrap_or("root"));
            0
        }
        "hostname" => {
            println!("{}", get_env("HOSTNAME").unwrap_or("nyxara"));
            0
        }
        "motd" => {
            if let Some(data) = crate::vfs::read_file("/motd") {
                if let Ok(s) = core::str::from_utf8(&data) {
                    print!("{}", s);
                }
                0
            } else {
                1
            }
        }
        "exit" | "quit" => {
            println!("Nyxara shell is the root kernel process and cannot exit. Type 'reboot' to restart.");
            0
        }
        "hello" => sys::run_elf_binary("hello", false),
        _ => {
            if sys::resolve_binary(command).is_some() {
                let argv: Vec<String> = slice.to_vec();
                let envp = env_strings();
                sys::run_elf_binary_args(&argv, &envp, false)
            } else {
                print_colored!(Color::LightRed, Color::Black, "Error: ");
                println!(
                    "Unknown command '{}'. Type 'help' for available commands.",
                    command
                );
                127
            }
        }
    }
}

fn cmd_ps() -> i32 {
    if !crate::canvas::is_rich_enabled() {
        crate::process::print_tasks();
        return 0;
    }

    let tasks = crate::process::task_snapshots();
    let max_ticks = tasks.iter().map(|t| t.ticks).max().unwrap_or(1).max(1) as usize;
    print_colored!(Color::LightCyan, Color::Black, "Tasks ({}):\n", tasks.len());

    let palette_bg = crate::framebuffer::palette::SURFACE0;
    let palette_border = crate::framebuffer::palette::SURFACE1;
    let font_h = crate::font::FONT_H;
    let font_w = crate::font::FONT_W;

    for task in &tasks {
        let Some((row, _)) = crate::canvas::reserve_rows(1) else {
            break;
        };
        let py = row * font_h + 1;
        let card_w = crate::framebuffer::width().saturating_sub(32).min(640);
        crate::framebuffer::draw_rounded_chip(
            16,
            py,
            card_w,
            font_h - 2,
            palette_bg,
            palette_border,
        );

        let state_color = match task.state {
            "running" => crate::framebuffer::palette::GREEN,
            "ready" => crate::framebuffer::palette::SKY,
            "sleep" => crate::framebuffer::palette::YELLOW,
            "zombie" => crate::framebuffer::palette::RED,
            _ => crate::framebuffer::palette::OVERLAY,
        };
        let pid_str = alloc::format!("PID {:<3}", task.pid);
        crate::framebuffer::draw_text_transparent(
            &pid_str,
            24,
            py,
            crate::framebuffer::palette::MAUVE,
        );

        let state_str = alloc::format!("{:<7}", task.state);
        crate::framebuffer::draw_text_transparent(&state_str, 24 + 8 * font_w, py, state_color);
        crate::framebuffer::draw_text_transparent(
            &task.name,
            24 + 16 * font_w,
            py,
            crate::framebuffer::palette::TEXT,
        );

        let bar_x = 24 + 34 * font_w;
        let bar_max = card_w.saturating_sub(bar_x - 16 + 11 * font_w);
        if bar_max >= 24 {
            let fill = ((task.ticks as usize) * bar_max / max_ticks).max(if task.ticks > 0 {
                3
            } else {
                0
            });
            crate::framebuffer::fill_rect(
                bar_x,
                py + 4,
                bar_max,
                6,
                crate::framebuffer::palette::BASE,
            );
            if fill > 0 {
                crate::framebuffer::fill_rect(bar_x, py + 4, fill, 6, state_color);
            }
            let tick_str = alloc::format!("{}t", task.ticks);
            crate::framebuffer::draw_text_transparent(
                &tick_str,
                bar_x + bar_max + 8,
                py,
                crate::framebuffer::palette::SUBTEXT,
            );
        }
    }
    0
}

fn cmd_env() -> i32 {
    with_shell_state(|state| {
        for (k, v) in state.env_entries() {
            println!("{}={}", k, v);
        }
    });
    0
}

fn cmd_export(args: &[String]) -> i32 {
    if args.is_empty() {
        with_shell_state(|state| {
            for (k, v) in state.env_entries() {
                println!("export {}=\"{}\"", k, v);
            }
        });
        return 0;
    }

    let mut status = 0;
    for arg in args {
        if let Some((key, val)) = arg.split_once('=') {
            if is_valid_var_name(key) {
                with_shell_state(|state| state.set_env(key, val));
            } else {
                print_colored!(Color::LightRed, Color::Black, "Error: ");
                println!("export: '{}' is not a valid identifier", key);
                status = 1;
            }
        } else if is_valid_var_name(arg) {
            with_shell_state(|state| {
                if state.get_env(arg).is_none() {
                    state.set_env(arg, "");
                }
            });
        } else {
            print_colored!(Color::LightRed, Color::Black, "Error: ");
            println!("export: '{}' is not a valid identifier", arg);
            status = 1;
        }
    }
    status
}

fn cmd_unset(args: &[String]) -> i32 {
    if args.is_empty() {
        print_colored!(Color::LightRed, Color::Black, "Usage: ");
        println!("unset <VAR...>");
        return 1;
    }
    for key in args {
        with_shell_state(|state| {
            state.unset_env(key);
        });
    }
    0
}

fn cmd_alias(args: &[String]) -> i32 {
    if args.is_empty() {
        with_shell_state(|state| {
            for (name, val) in state.alias_entries() {
                println!("alias {}='{}'", name, val);
            }
        });
        return 0;
    }

    let mut status = 0;
    for arg in args {
        if let Some((name, val)) = arg.split_once('=') {
            if name.is_empty() || name.contains(char::is_whitespace) {
                print_colored!(Color::LightRed, Color::Black, "Error: ");
                println!("alias: invalid alias name '{}'", name);
                status = 1;
            } else {
                with_shell_state(|state| state.set_alias(name, val));
            }
        } else {
            let found = with_shell_state(|state| {
                state.get_alias(arg).map(|v| {
                    println!("alias {}='{}'", arg, v);
                })
            });
            if found.is_none() {
                print_colored!(Color::LightRed, Color::Black, "Error: ");
                println!("alias: {} not found", arg);
                status = 1;
            }
        }
    }
    status
}

fn cmd_unalias(args: &[String]) -> i32 {
    if args.is_empty() {
        print_colored!(Color::LightRed, Color::Black, "Usage: ");
        println!("unalias <name...> | -a");
        return 1;
    }
    if args.len() == 1 && args[0] == "-a" {
        let names = alias_names();
        with_shell_state(|state| {
            for name in names {
                state.unset_alias(&name);
            }
        });
        return 0;
    }

    let mut status = 0;
    for name in args {
        let removed = with_shell_state(|state| state.unset_alias(name));
        if !removed {
            print_colored!(Color::LightRed, Color::Black, "Error: ");
            println!("unalias: {} not found", name);
            status = 1;
        }
    }
    status
}
