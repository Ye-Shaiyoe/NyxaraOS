#![no_std]
#![no_main]

#[path = "nyxrt.rs"]
mod nyxrt;

use nyxrt::{Args, Env};

entry!(main);

fn main(args: Args, _env: Env) -> i32 {
    let mut paths = args.skip(1).peekable();
    if paths.peek().is_none() {
        eprintln!("Usage: rstat <path> [path...]");
        return 1;
    }

    let mut exit_code = 0;
    for path in paths {
        match nyxrt::stat(path) {
            Ok(st) => {
                println!(
                    "{}: type={} size={} mode=0x{:x} offset={}",
                    path,
                    nyxrt::file_type_name(st.st_type),
                    st.st_size,
                    st.st_mode,
                    st.st_offset
                );
            }
            Err(err) => {
                eprintln!("rstat: '{}': errno {}", path, -err);
                exit_code = 1;
            }
        }
    }

    exit_code
}
