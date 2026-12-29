#![no_std]
#![no_main]

#[path = "nyxrt.rs"]
mod nyxrt;

use nyxrt::{Args, Env};

entry!(main);

fn main(args: Args, env: Env) -> i32 {
    let user = env.get("USER").unwrap_or("unknown");
    let host = env.get("HOSTNAME").unwrap_or("nyxara");

    let mut cwd_buf = [0u8; 128];
    let cwd = nyxrt::getcwd(&mut cwd_buf).unwrap_or("?");

    println!(
        "Hello {}@{} from modern Rust userland! (pid={}, cwd={})",
        user,
        host,
        nyxrt::getpid(),
        cwd
    );

    for (i, arg) in args.skip(1).enumerate() {
        println!("  arg[{}] = {:?}", i, arg);
    }

    0
}
