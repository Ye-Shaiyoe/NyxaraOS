use crate::vfs::InodeType;
use crate::vga::Color;
use crate::{print, print_colored, println};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

fn read_source_bytes(file: Option<&str>, usage: &str) -> Result<Vec<u8>, i32> {
    if let Some(path) = file {
        if path != "-" {
            if let Some((_, kind, _)) = crate::vfs::stat(path) {
                if kind == InodeType::Directory {
                    print_colored!(Color::LightRed, Color::Black, "Error: ");
                    println!("'{}' is a directory", path);
                    return Err(1);
                }
            }
            return crate::vfs::read_file(path).ok_or_else(|| {
                print_colored!(Color::LightRed, Color::Black, "Error: ");
                println!("File '{}' not found", path);
                1
            });
        }
    }

    if crate::commands::has_pipe_stdin() {
        return Ok(crate::commands::take_pipe_stdin());
    }

    print_colored!(Color::LightRed, Color::Black, "Usage: ");
    println!("{}", usage);
    Err(1)
}

fn split_lines(data: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(data);
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|s| String::from(s.trim_end_matches('\r')))
        .collect();
    if text.ends_with('\n') && lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines
}

fn parse_line_count_flag(args: &[String], usage: &str) -> Result<(usize, Option<String>), i32> {
    let mut count: usize = 10;
    let mut file: Option<String> = None;
    let mut i = 0;

    while i < args.len() {
        let arg = &args[i];
        if arg == "-n" {
            i += 1;
            let Some(val) = args.get(i) else {
                print_colored!(Color::LightRed, Color::Black, "Usage: ");
                println!("{}", usage);
                return Err(1);
            };
            count = val.parse::<usize>().map_err(|_| {
                print_colored!(Color::LightRed, Color::Black, "Error: ");
                println!("Invalid line count '{}'", val);
                1
            })?;
        } else if let Some(rest) = arg.strip_prefix("-n") {
            count = rest.parse::<usize>().map_err(|_| {
                print_colored!(Color::LightRed, Color::Black, "Error: ");
                println!("Invalid line count '{}'", rest);
                1
            })?;
        } else if let Some(rest) = arg.strip_prefix('-') {
            if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                count = rest.parse::<usize>().unwrap_or(10);
            } else {
                print_colored!(Color::LightRed, Color::Black, "Usage: ");
                println!("{}", usage);
                return Err(1);
            }
        } else if file.is_none() {
            file = Some(arg.clone());
        } else {
            print_colored!(Color::LightRed, Color::Black, "Usage: ");
            println!("{}", usage);
            return Err(1);
        }
        i += 1;
    }

    Ok((count, file))
}

fn contains_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.len() > h.len() {
        return false;
    }
    h.windows(n.len()).any(|w| {
        w.iter()
            .zip(n.iter())
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    })
}

/// Filter lines matching a pattern from files or piped stdin.
pub fn cmd_grep(args: &[String]) -> i32 {
    let mut ignore_case = false;
    let mut line_numbers = false;
    let mut invert = false;
    let mut count_only = false;
    let mut positional: Vec<&str> = Vec::new();

    for arg in args {
        if arg.starts_with('-') && arg.len() > 1 {
            for b in arg[1..].bytes() {
                match b {
                    b'i' => ignore_case = true,
                    b'n' => line_numbers = true,
                    b'v' => invert = true,
                    b'c' => count_only = true,
                    _ => {
                        print_colored!(Color::LightRed, Color::Black, "Usage: ");
                        println!("grep [-i] [-n] [-v] [-c] <pattern> [file...]");
                        return 2;
                    }
                }
            }
        } else {
            positional.push(arg.as_str());
        }
    }

    let Some(&pattern) = positional.first() else {
        print_colored!(Color::LightRed, Color::Black, "Usage: ");
        println!("grep [-i] [-n] [-v] [-c] <pattern> [file...]");
        return 2;
    };

    let files = &positional[1..];
    let multi_file = files.len() > 1;
    let mut total_matches = 0usize;

    let sources: Vec<Option<&str>> = if files.is_empty() {
        alloc::vec![None]
    } else {
        files.iter().map(|&f| Some(f)).collect()
    };

    for src in sources {
        let Ok(data) = read_source_bytes(src, "grep [-i] [-n] [-v] [-c] <pattern> [file...]")
        else {
            return 2;
        };
        let lines = split_lines(&data);
        let mut file_matches = 0usize;

        for (idx, line) in lines.iter().enumerate() {
            let matched = if ignore_case {
                contains_ignore_ascii_case(line, pattern)
            } else {
                line.contains(pattern)
            };
            let keep = if invert { !matched } else { matched };
            if keep {
                file_matches += 1;
                total_matches += 1;
                if !count_only {
                    let prefix = match (multi_file, src, line_numbers) {
                        (true, Some(name), true) => format!("{}:{}:", name, idx + 1),
                        (true, Some(name), false) => format!("{}:", name),
                        (false, _, true) => format!("{}:", idx + 1),
                        _ => String::new(),
                    };
                    println!("{}{}", prefix, line);
                }
            }
        }

        if count_only {
            if multi_file {
                if let Some(name) = src {
                    println!("{}:{}", name, file_matches);
                }
            } else {
                println!("{}", file_matches);
            }
        }
    }

    if total_matches > 0 {
        0
    } else {
        1
    }
}

/// Print the first N lines of a file or piped stdin.
pub fn cmd_head(args: &[String]) -> i32 {
    let Ok((count, file)) = parse_line_count_flag(args, "head [-n lines] [file]") else {
        return 1;
    };
    let Ok(data) = read_source_bytes(file.as_deref(), "head [-n lines] [file]") else {
        return 1;
    };
    for line in split_lines(&data).into_iter().take(count) {
        println!("{}", line);
    }
    0
}

/// Print the last N lines of a file or piped stdin.
pub fn cmd_tail(args: &[String]) -> i32 {
    let Ok((count, file)) = parse_line_count_flag(args, "tail [-n lines] [file]") else {
        return 1;
    };
    let Ok(data) = read_source_bytes(file.as_deref(), "tail [-n lines] [file]") else {
        return 1;
    };
    let lines = split_lines(&data);
    let skip = lines.len().saturating_sub(count);
    for line in lines.into_iter().skip(skip) {
        println!("{}", line);
    }
    0
}

/// Count lines, words, and bytes in a file or piped stdin.
pub fn cmd_wc(args: &[String]) -> i32 {
    let mut show_lines = false;
    let mut show_words = false;
    let mut show_bytes = false;
    let mut file: Option<&str> = None;

    for arg in args {
        if arg.starts_with('-') && arg.len() > 1 {
            for b in arg[1..].bytes() {
                match b {
                    b'l' => show_lines = true,
                    b'w' => show_words = true,
                    b'c' => show_bytes = true,
                    _ => {
                        print_colored!(Color::LightRed, Color::Black, "Usage: ");
                        println!("wc [-l] [-w] [-c] [file]");
                        return 1;
                    }
                }
            }
        } else if file.is_none() {
            file = Some(arg.as_str());
        } else {
            print_colored!(Color::LightRed, Color::Black, "Usage: ");
            println!("wc [-l] [-w] [-c] [file]");
            return 1;
        }
    }

    if !show_lines && !show_words && !show_bytes {
        show_lines = true;
        show_words = true;
        show_bytes = true;
    }

    let Ok(data) = read_source_bytes(file, "wc [-l] [-w] [-c] [file]") else {
        return 1;
    };

    let line_count = data.iter().filter(|&&b| b == b'\n').count();
    let word_count = core::str::from_utf8(&data)
        .map(|s| s.split_whitespace().count())
        .unwrap_or(0);
    let byte_count = data.len();

    let mut fields = Vec::new();
    if show_lines {
        fields.push(format!("{}", line_count));
    }
    if show_words {
        fields.push(format!("{}", word_count));
    }
    if show_bytes {
        fields.push(format!("{}", byte_count));
    }
    if let Some(name) = file {
        println!("{} {}", fields.join(" "), name);
    } else {
        println!("{}", fields.join(" "));
    }
    0
}

/// Sort lines of a file or piped stdin.
pub fn cmd_sort(args: &[String]) -> i32 {
    let mut reverse = false;
    let mut unique = false;
    let mut file: Option<&str> = None;

    for arg in args {
        if arg.starts_with('-') && arg.len() > 1 {
            for b in arg[1..].bytes() {
                match b {
                    b'r' => reverse = true,
                    b'u' => unique = true,
                    _ => {
                        print_colored!(Color::LightRed, Color::Black, "Usage: ");
                        println!("sort [-r] [-u] [file]");
                        return 1;
                    }
                }
            }
        } else if file.is_none() {
            file = Some(arg.as_str());
        } else {
            print_colored!(Color::LightRed, Color::Black, "Usage: ");
            println!("sort [-r] [-u] [file]");
            return 1;
        }
    }

    let Ok(data) = read_source_bytes(file, "sort [-r] [-u] [file]") else {
        return 1;
    };

    let mut lines = split_lines(&data);
    lines.sort();
    if reverse {
        lines.reverse();
    }
    if unique {
        lines.dedup();
    }
    for line in lines {
        println!("{}", line);
    }
    0
}

/// Filter adjacent duplicate lines from a file or piped stdin.
pub fn cmd_uniq(args: &[String]) -> i32 {
    let mut show_count = false;
    let mut ignore_case = false;
    let mut file: Option<&str> = None;

    for arg in args {
        if arg.starts_with('-') && arg.len() > 1 {
            for b in arg[1..].bytes() {
                match b {
                    b'c' => show_count = true,
                    b'i' => ignore_case = true,
                    _ => {
                        print_colored!(Color::LightRed, Color::Black, "Usage: ");
                        println!("uniq [-c] [-i] [file]");
                        return 1;
                    }
                }
            }
        } else if file.is_none() {
            file = Some(arg.as_str());
        } else {
            print_colored!(Color::LightRed, Color::Black, "Usage: ");
            println!("uniq [-c] [-i] [file]");
            return 1;
        }
    }

    let Ok(data) = read_source_bytes(file, "uniq [-c] [-i] [file]") else {
        return 1;
    };

    let lines = split_lines(&data);
    let mut groups: Vec<(String, usize)> = Vec::new();
    for line in lines {
        let same = groups.last().is_some_and(|(prev, _)| {
            if ignore_case {
                prev.eq_ignore_ascii_case(&line)
            } else {
                prev == &line
            }
        });
        if same {
            if let Some(last) = groups.last_mut() {
                last.1 += 1;
            }
        } else {
            groups.push((line, 1));
        }
    }

    for (line, count) in groups {
        if show_count {
            println!("{:>4} {}", count, line);
        } else {
            println!("{}", line);
        }
    }
    0
}

/// Write piped stdin both to stdout and to a VFS file.
pub fn cmd_tee(args: &[String]) -> i32 {
    let mut append = false;
    let mut file: Option<&str> = None;

    for arg in args {
        if arg == "-a" {
            append = true;
        } else if file.is_none() {
            file = Some(arg.as_str());
        } else {
            print_colored!(Color::LightRed, Color::Black, "Usage: ");
            println!("tee [-a] <file>");
            return 1;
        }
    }

    let Some(path) = file else {
        print_colored!(Color::LightRed, Color::Black, "Usage: ");
        println!("tee [-a] <file>");
        return 1;
    };

    let input = if crate::commands::has_pipe_stdin() {
        crate::commands::take_pipe_stdin()
    } else {
        Vec::new()
    };

    let mut out_data = if append {
        crate::vfs::read_file(path).unwrap_or_default()
    } else {
        Vec::new()
    };
    out_data.extend_from_slice(&input);

    if crate::vfs::write_file(path, &out_data).is_err() {
        print_colored!(Color::LightRed, Color::Black, "Error: ");
        println!("Failed to write to '{}'", path);
        return 1;
    }

    if let Ok(s) = core::str::from_utf8(&input) {
        print!("{}", s);
    } else {
        for b in input {
            print!("{}", b as char);
        }
    }
    0
}

/// Evaluate POSIX-like conditional expressions (`test` / `[`).
pub fn cmd_test(args: &[String], bracket_mode: bool) -> i32 {
    let slice = if bracket_mode {
        if args.last().map(|s| s.as_str()) != Some("]") {
            print_colored!(Color::LightRed, Color::Black, "Error: ");
            println!("[: missing ']'");
            return 2;
        }
        &args[..args.len() - 1]
    } else {
        args
    };

    if slice.is_empty() {
        return 1;
    }

    let (negated, expr) = if slice[0] == "!" {
        (true, &slice[1..])
    } else {
        (false, slice)
    };

    let matched = match expr {
        [] => false,
        [val] => !val.is_empty(),
        [op, val] => match op.as_str() {
            "-e" => crate::vfs::stat(val).is_some(),
            "-f" => crate::vfs::stat(val).is_some_and(|(_, k, _)| k == InodeType::File),
            "-d" => crate::vfs::stat(val).is_some_and(|(_, k, _)| k == InodeType::Directory),
            "-s" => crate::vfs::stat(val).is_some_and(|(_, k, sz)| k == InodeType::File && sz > 0),
            "-z" => val.is_empty(),
            "-n" => !val.is_empty(),
            _ => return 2,
        },
        [lhs, op, rhs] => match op.as_str() {
            "=" | "==" => lhs == rhs,
            "!=" => lhs != rhs,
            "-eq" | "-ne" | "-lt" | "-le" | "-gt" | "-ge" => {
                let (Ok(a), Ok(b)) = (lhs.parse::<i32>(), rhs.parse::<i32>()) else {
                    return 2;
                };
                match op.as_str() {
                    "-eq" => a == b,
                    "-ne" => a != b,
                    "-lt" => a < b,
                    "-le" => a <= b,
                    "-gt" => a > b,
                    "-ge" => a >= b,
                    _ => false,
                }
            }
            _ => return 2,
        },
        _ => return 2,
    };

    let final_ok = if negated { !matched } else { matched };
    if final_ok {
        0
    } else {
        1
    }
}
