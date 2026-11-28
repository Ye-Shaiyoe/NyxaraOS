use crate::vga::Color;
use crate::vfs::InodeType;
use crate::{print, println, print_colored};
use alloc::string::String;
use super::utils::print_pad_right;

fn two_paths(args: &[String]) -> Option<(&str, &str)> {
    if args.len() != 2 {
        return None;
    }
    Some((args[0].as_str(), args[1].as_str()))
}

pub fn cmd_pwd() -> i32 {
    println!("{}", crate::vfs::current_dir());
    0
}

pub fn cmd_cd(args: &[String]) -> i32 {
    let prev = crate::vfs::current_dir();
    let target_buf: String;
    let target = if args.is_empty() {
        crate::commands::get_env("HOME").unwrap_or("/")
    } else if args.len() > 1 {
        print_colored!(Color::LightRed, Color::Black, "Usage: ");
        println!("cd <directory>");
        return 1;
    } else if args[0] == "-" {
        if let Some(old) = crate::commands::get_env("OLDPWD") {
            target_buf = String::from(old);
            println!("{}", target_buf);
            target_buf.as_str()
        } else {
            print_colored!(Color::LightRed, Color::Black, "Error: ");
            println!("OLDPWD not set");
            return 1;
        }
    } else {
        args[0].as_str()
    };

    if crate::vfs::change_dir(target).is_err() {
        print_colored!(Color::LightRed, Color::Black, "Error: ");
        println!("Directory '{}' not found", target);
        return 1;
    }

    crate::commands::set_env("OLDPWD", &prev);
    let now = crate::vfs::current_dir();
    crate::commands::set_env("PWD", &now);
    0
}

pub fn cmd_mkdir(args: &[String]) -> i32 {
    let (is_p, dir_path) = match args {
        [flag, path] if flag == "-p" => (true, path.as_str()),
        [path] if path != "-p" => (false, path.as_str()),
        _ => {
            print_colored!(Color::LightRed, Color::Black, "Usage: ");
            println!("mkdir [-p] <directory>");
            return 1;
        }
    };

    let res = if is_p {
        crate::vfs::make_dir_p(dir_path)
    } else {
        crate::vfs::make_dir(dir_path)
    };

    if res.is_err() {
        print_colored!(Color::LightRed, Color::Black, "Error: ");
        println!("Failed to create directory '{}'", dir_path);
        return 1;
    }
    0
}

pub fn cmd_rm(args: &[String]) -> i32 {
    let [path] = args else {
        print_colored!(Color::LightRed, Color::Black, "Usage: ");
        println!("rm <file>");
        return 1;
    };
    if crate::vfs::remove_file(path).is_err() {
        print_colored!(Color::LightRed, Color::Black, "Error: ");
        println!("Cannot remove file '{}'", path);
        return 1;
    }
    0
}

pub fn cmd_rmdir(args: &[String]) -> i32 {
    let [path] = args else {
        print_colored!(Color::LightRed, Color::Black, "Usage: ");
        println!("rmdir <empty-directory>");
        return 1;
    };
    if crate::vfs::remove_dir(path).is_err() {
        print_colored!(Color::LightRed, Color::Black, "Error: ");
        println!("Cannot remove directory '{}' (it must be empty and not be the current directory)", path);
        return 1;
    }
    0
}

pub fn cmd_cp(args: &[String]) -> i32 {
    let Some((source, destination)) = two_paths(args) else {
        print_colored!(Color::LightRed, Color::Black, "Usage: ");
        println!("cp <source> <destination>");
        return 1;
    };
    if crate::vfs::copy_file(source, destination).is_err() {
        print_colored!(Color::LightRed, Color::Black, "Error: ");
        println!("Cannot copy '{}' to '{}'", source, destination);
        return 1;
    }
    0
}

pub fn cmd_mv(args: &[String]) -> i32 {
    let Some((source, destination)) = two_paths(args) else {
        print_colored!(Color::LightRed, Color::Black, "Usage: ");
        println!("mv <source> <destination>");
        return 1;
    };
    if crate::vfs::move_file(source, destination).is_err() {
        print_colored!(Color::LightRed, Color::Black, "Error: ");
        println!("Cannot move '{}' to '{}'", source, destination);
        return 1;
    }
    0
}

pub fn cmd_stat(args: &[String]) -> i32 {
    let target = args.first().map(|s| s.as_str()).unwrap_or(".");
    match crate::vfs::stat(target) {
        Some((name, kind, size)) => {
            println!("Path : {}", name);
            println!("Type : {:?}", kind);
            println!("Size : {} bytes", size);
            0
        }
        None => {
            print_colored!(Color::LightRed, Color::Black, "Error: ");
            println!("Path '{}' not found", target);
            1
        }
    }
}

pub fn cmd_ls(args: &[String]) -> i32 {
    let mut target_path = "";
    for part in args {
        if !part.starts_with('-') {
            target_path = part.as_str();
            break;
        }
    }

    match crate::vfs::list_dir(target_path) {
        Ok(entries) => {
            print_colored!(Color::LightCyan, Color::Black, "VFS: {}\n", if target_path.is_empty() { "." } else { target_path });
            if entries.is_empty() {
                println!("  (empty)");
                return 0;
            }
            for (name, size, kind) in entries {
                print!("  ");
                print_pad_right(&name, 16);
                if kind == InodeType::Directory {
                    println!("<DIR>");
                } else {
                    println!("{} bytes", size);
                }
            }
            0
        }
        Err(_) => {
            if let Some((_, kind, size)) = crate::vfs::stat(target_path) {
                if kind == InodeType::File {
                    print_colored!(Color::LightCyan, Color::Black, "VFS: {}\n", target_path);
                    print!("  ");
                    let display_name = target_path.rsplit('/').next().unwrap_or(target_path);
                    print_pad_right(display_name, 16);
                    println!("{} bytes", size);
                    return 0;
                }
            }
            print_colored!(Color::LightRed, Color::Black, "Error: ");
            println!("Path '{}' not found", if target_path.is_empty() { "." } else { target_path });
            1
        }
    }
}

pub fn cmd_cat(args: &[String]) -> i32 {
    if args.is_empty() {
        if crate::commands::has_pipe_stdin() {
            let data = crate::commands::take_pipe_stdin();
            print_cat_bytes(&data);
            return 0;
        }
        print_colored!(Color::LightRed, Color::Black, "Usage: ");
        println!("cat <filename...>");
        return 1;
    }

    let mut status = 0;
    for file in args {
        if file == "-" {
            if crate::commands::has_pipe_stdin() {
                let data = crate::commands::take_pipe_stdin();
                print_cat_bytes(&data);
            }
            continue;
        }

        if let Some((_, kind, _)) = crate::vfs::stat(file) {
            if kind == InodeType::Directory {
                print_colored!(Color::LightRed, Color::Black, "Error: ");
                println!("'{}' is a directory", file);
                status = 1;
                continue;
            }
        }

        match crate::vfs::read_file(file) {
            Some(data) => print_cat_bytes(&data),
            None => {
                print_colored!(Color::LightRed, Color::Black, "Error: ");
                println!("File '{}' not found", file);
                status = 1;
            }
        }
    }
    status
}

fn print_cat_bytes(data: &[u8]) {
    if let Ok(s) = core::str::from_utf8(data) {
        print!("{}", s);
        if !s.is_empty() && !s.ends_with('\n') {
            println!("");
        }
    } else {
        for b in data {
            print!("{:02X} ", b);
        }
        println!("");
    }
}

pub fn cmd_touch(args: &[String]) -> i32 {
    if args.is_empty() {
        print_colored!(Color::LightRed, Color::Black, "Usage: ");
        println!("touch <filename...>");
        return 1;
    }

    let mut status = 0;
    for file in args {
        if crate::vfs::read_file(file).is_some() {
            continue;
        }
        if crate::vfs::write_file(file, b"").is_err() {
            print_colored!(Color::LightRed, Color::Black, "Error: ");
            println!("Failed to create file '{}'", file);
            status = 1;
        }
    }
    status
}

pub fn cmd_write(args: &[String]) -> i32 {
    if args.is_empty() {
        print_colored!(Color::LightRed, Color::Black, "Usage: ");
        println!("write <filename> <content>");
        return 1;
    }
    let file = &args[0];
    let text = args[1..].join(" ");

    let mut data = alloc::vec::Vec::new();
    data.extend_from_slice(text.as_bytes());
    data.push(b'\n');

    if crate::vfs::write_file(file, &data).is_err() {
        print_colored!(Color::LightRed, Color::Black, "Error: ");
        println!("Failed to write to file '{}'", file);
        return 1;
    }
    0
}
