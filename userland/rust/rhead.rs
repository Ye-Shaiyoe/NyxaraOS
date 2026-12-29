#![no_std]
#![no_main]

#[path = "nyxrt.rs"]
mod nyxrt;

use nyxrt::{Args, Env};

entry!(main);

fn dump_first_lines(fd: i32, max_lines: usize) -> nyxrt::Result<()> {
    if max_lines == 0 {
        return Ok(());
    }

    let mut buf = [0u8; 512];
    let mut lines_seen = 0usize;

    loop {
        let n = nyxrt::read(fd, &mut buf)?;
        if n == 0 {
            return Ok(());
        }

        let mut end = n;
        for (i, &b) in buf[..n].iter().enumerate() {
            if b == b'\n' {
                lines_seen += 1;
                if lines_seen >= max_lines {
                    end = i + 1;
                    break;
                }
            }
        }

        nyxrt::write_all(nyxrt::STDOUT_FILENO, &buf[..end])?;
        if lines_seen >= max_lines {
            return Ok(());
        }
    }
}

fn parse_usize(s: &str) -> Option<usize> {
    if s.is_empty() {
        return None;
    }
    let mut val = 0usize;
    for &b in s.as_bytes() {
        if !b.is_ascii_digit() {
            return None;
        }
        val = val.checked_mul(10)?.checked_add((b - b'0') as usize)?;
    }
    Some(val)
}

fn main(args: Args, _env: Env) -> i32 {
    let mut iter = args.skip(1).peekable();
    let mut max_lines = 10usize;

    if iter.peek() == Some(&"-n") {
        let _ = iter.next();
        match iter.next().and_then(parse_usize) {
            Some(n) => max_lines = n,
            None => {
                eprintln!("Usage: rhead [-n lines] [file...]");
                return 1;
            }
        }
    }

    if iter.peek().is_none() {
        return if dump_first_lines(nyxrt::STDIN_FILENO, max_lines).is_ok() {
            0
        } else {
            1
        };
    }

    let mut exit_code = 0;
    for path in iter {
        if path == "-" {
            if dump_first_lines(nyxrt::STDIN_FILENO, max_lines).is_err() {
                exit_code = 1;
            }
            continue;
        }

        match nyxrt::open(path, nyxrt::O_RDONLY) {
            Ok(file) => {
                if let Err(err) = dump_first_lines(file.as_raw(), max_lines) {
                    eprintln!("rhead: '{}': read error (errno {})", path, -err);
                    exit_code = 1;
                }
            }
            Err(err) => {
                eprintln!("rhead: '{}': cannot open (errno {})", path, -err);
                exit_code = 1;
            }
        }
    }

    exit_code
}
