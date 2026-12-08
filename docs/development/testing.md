# Testing Nyxara

Nyxara has host-run Rust unit tests for decoupled kernel/shell modules, an in-kernel VMM self-test suite, and QEMU boot/runtime verification. These checks cover different layers and complement one another.

## Host Unit Tests

Run each test target from the repository root:

```bash
make test-line-editor
make test-vfs
make test-shell
make test-canvas
```

Each target compiles its test harness with `rustc --edition 2021 --test` and executes it on the host:

| Target | Test File | Coverage |
|---|---|---|
| `make test-line-editor` | `tests/line_editor_test.rs` | `LineEditor` insertion, backspace, word motion, selection, cursor clamping, `set_cursor` (7 tests) |
| `make test-vfs` | `tests/vfs_test.rs` | `vfs.rs` file/directory CRUD, path normalization, `cp`, `mv`, `mkdir -p`, `stat`, `list_dir` (1 test) |
| `make test-shell` | `tests/shell_test.rs` | `shell_lang.rs` quoting, `$VAR`/`$?`/`~` expansion, aliases, pipelines, redirections, chaining, syntax errors (6 tests) |
| `make test-canvas` | `tests/canvas_test.rs` | `canvas_core.rs` `HitboxRegistry` scrolling/eviction/hover transitions, `P3`/`P6` PPM parser, chart arg parser, byte classifier (4 tests) |

## Kernel Build and QEMU Smoke Tests

Build the bootable OS image (`nyxara.img`) and persistent disk (`nyxara_disk.img`):

```bash
make
```

For an interactive QEMU session with serial output attached to stdio:

```bash
make run-serial
```

During boot, the kernel automatically executes:
1. `SYS_WRITE` syscall verification (`[Syscall stdout] POSIX syscall test verified at boot.`).
2. `vmm::test_vmm()`, logging `[VMM Test] All VMM tests PASSED!`.
3. Round-robin scheduler initialization (`[Scheduler] Round-robin scheduler initialized (1 tasks).`).

## Current Coverage Limits

- Host unit tests cover decoupled pure-Rust subsystems (`line_editor`, `vfs`, `shell_lang`, `canvas_core`).
- Framebuffer pixel rendering, PS/2 IRQ delivery, ATA disk I/O, and Ring 3 transitions are verified in QEMU rather than host unit tests.
- There is not yet a single aggregate `make test` target or automated QEMU expect harness in the Makefile.
