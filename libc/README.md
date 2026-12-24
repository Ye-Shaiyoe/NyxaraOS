# Nyxara libc

Freestanding 32-bit i386 C library and syscall wrappers for Ring 3 programs on NyxaraOS. It is compiled with `-nostdinc -nostdlib -fno-pie`, linked by `userland/user.ld`, and embedded into the kernel initrd by `tools/generate_initrd.py`.

## Layout

| Path | Purpose |
|---|---|
| `include/` | Minimal freestanding headers (`unistd.h`, `fcntl.h`, `stdio.h`, `stdlib.h`, `string.h`, `errno.h`, `sys/types.h`, `sys/stat.h`). |
| `crt0.asm` / `crt0.c` | `_start` parses the kernel-provided `[argc, argv..., NULL, envp..., NULL]` stack block, aligns the stack, calls `__libc_start`, stores `environ`, and invokes `main(argc, argv, envp)` before `exit()`. |
| `syscall.c` | Linux-i386 numbered `int 0x80` wrappers. Negative kernel returns are converted to `-1` with `errno` set. |
| `string.c` | `memset`, `memcpy`, `memmove`, `memcmp`, `strlen`, `strcmp`, `strncmp`, `strcpy`, `strncpy`, `strchr`. |
| `stdio.c` | Unbuffered `putchar` and `puts` over `write(STDOUT_FILENO, ...)`. |

## Syscall ABI

Syscall numbers follow the Linux i386 table used by the kernel: `exit=1`, `fork=2`, `read=3`, `write=4`, `open=5`, `close=6`, `waitpid=7`, `execve=11`, `chdir=12`, `lseek=19`, `getpid=20`, `pipe=42`, `dup2=63`, `stat=106`, `fstat=108`, `getcwd=183`. Arguments are passed in `EBX`, `ECX`, and `EDX` with the number in `EAX`.

`struct stat` (24 bytes) is ABI-compatible with the kernel `Stat` layout: `st_type`, `st_size`, `st_mode`, `st_fd`, `st_offset`, `st_reserved`. Type constants are `ST_TYPE_FILE`, `ST_TYPE_DIR`, `ST_TYPE_CHAR`, and `ST_TYPE_FIFO`.

## Building and Self-Test

`make` compiles the objects into `build/libc_*.o` and links `userland/demo.c` into `build/demo.elf`, registered as `/bin/demo`. The demo is a Ring 3 self-test covering argv/envp, cwd, files, stat/lseek, pipes/dup2, fork/COW/waitpid, inherited shared file offsets, and `execve`:

```text
run demo alpha beta
```

It prints `demo: ALL PASSED` and exits 0.

## Current Limits

- No dynamic memory allocator, `FILE` streams, `printf` family, signals, or threads.
- `open` accepts only `O_RDONLY`, `O_WRONLY`, `O_RDWR`, `O_CREAT`, `O_TRUNC`, and `O_APPEND`.
- No environment helpers such as `getenv`/`setenv`; programs can inspect `envp` or `environ` directly.
