# NixOS Development Environment & Toolchain Config

Nyxara OS provides declarative toolchain and formatting configuration files at the repository root:

- `shell.nix` — Reproducible development shell for NixOS / Nix users.
- `rust-toolchain.toml` — Pinned Rust channel, target, and components.
- `rustfmt.toml` — Consistent Rust formatting rules.

---

## Using `shell.nix`

Enter the development shell from the repository root:

```bash
nix-shell
```

### Packages Provided

`shell.nix` uses `pkgs.mkShellNoCC` with the following packages:

| Package | Role |
|---|---|
| `gcc_multi` | GCC with 32-bit multilib support (`-m32`) |
| `binutils` | GNU `ld` and `objcopy` |
| `nasm` | Netwide Assembler for MBR and kernel/userland stubs |
| `gnumake` | GNU Make build orchestration |
| `python3` | Runs `tools/generate_initrd.py` |
| `qemu` | `qemu-system-i386` emulator |
| `rustup` | Rust toolchain manager |
| `gdb` | Remote kernel debugging |

### Post-Entry Rust Setup

After entering `nix-shell` for the first time, initialize the Rust toolchain and 32-bit target:

```bash
rustup default stable
rustup target add i686-unknown-linux-gnu
```

Once installed, build and run as usual:

```bash
make
make run
```

---

## Rust Toolchain (`rust-toolchain.toml`)

```toml
[toolchain]
channel = "stable"
targets = ["i686-unknown-linux-gnu"]
components = ["rustfmt", "clippy"]
```

Ensures contributors use the `stable` channel with the `i686-unknown-linux-gnu` target plus `rustfmt` and `clippy`.

---

## Formatting (`rustfmt.toml`)

```toml
max_width = 100
tab_spaces = 4
edition = "2021"
use_small_heuristics = "Default"
newline_style = "Unix"
```

Format Rust sources before submitting changes with:

```bash
rustfmt --config-path rustfmt.toml <file.rs>
```
