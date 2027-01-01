# Shell Commands Reference

Nyxara OS includes over 55 built-in shell commands implemented across `rust/src/commands/` (`mod.rs`, `fs.rs`, `sys.rs`, `net.rs`, `utils.rs`, `filters.rs`) and `rust/src/canvas.rs`. Commands support quoting (`'...'`, `"..."`, `\`), variable expansion (`$VAR`, `${VAR}`, `$?`, `~`), aliases, pipelines (`|`), redirections (`>`, `>>`, `<`), chaining (`;`, `&&`, `||`), and `$PATH` ELF execution.

---

### System & Hardware Diagnostics

#### `help`
- **Syntax**: `help`
- **Description**: Displays the complete list of available built-in commands with concise usage summaries.

#### `about` / `version`
- **Syntax**: `about` or `version`
- **Description**: Displays operating system metadata, architecture specifications, and language distribution (C, NASM, Rust).

#### `uname [-a]`
- **Syntax**: `uname` or `uname -a`
- **Description**: Prints the OS name (`NyxaraOS`), or full kernel/architecture string with `-a`.

#### `whoami` / `hostname` / `motd`
- **Syntax**: `whoami`, `hostname`, `motd`
- **Description**:
  - `whoami`: Prints `$USER` (defaults to `root`).
  - `hostname`: Prints `$HOSTNAME` (defaults to `nyxara`).
  - `motd`: Prints the contents of `/motd` from VFS.

#### `sysinfo`
- **Syntax**: `sysinfo`
- **Description**: Inspects low-level hardware state: CPU mode (32-bit Protected Mode), current stack pointer (`ESP`), PIT ticks (100 Hz), uptime, IDT interrupt range, and Serial COM1 status.

#### `free` / `meminfo`
- **Syntax**: `free` or `meminfo`
- **Description**: Reports Physical Memory Manager (PMM) usage, Kernel Heap usage/capacity/peak, and Virtual Memory Manager (VMM) paging stats (`CR3`, mapped pages, demand faults). In Unified Rich-Canvas mode, renders inline PMM and Kernel Heap gauge bars with a peak-usage marker and a clickable `[Run VMM Self-Test]` chip.

#### `uptime`
- **Syntax**: `uptime`
- **Description**: Prints elapsed time since boot in minutes, seconds, and total milliseconds.

#### `date` / `time`
- **Syntax**: `date` / `time`
- **Description**: Queries the CMOS Real-Time Clock (RTC) and prints the current date (`YYYY-MM-DD`) or 24-hour time (`HH:MM:SS`).

#### `lalaufetch`
- **Syntax**: `lalaufetch`
- **Description**: Fastfetch-style system overview with a gradient galaxy logo, OS/kernel metadata, uptime, PMM memory usage, CPUID vendor/brand strings, paging status, and active display mode.

---

### Processes, Userland & Virtual Memory

#### `ps`
- **Syntax**: `ps`
- **Description**: Lists active kernel and userland tasks (`PID`, `PPID`, `STATE`, `TICKS`, `NAME`). In Rich-Canvas mode, renders color-coded task cards with relative CPU tick bars.

#### `yield` / `sleep <ticks>`
- **Syntax**: `yield` or `sleep <ticks>`
- **Description**:
  - `yield`: Voluntarily yields the CPU to the round-robin scheduler.
  - `sleep <ticks>`: Blocks the current task for the specified number of 100 Hz PIT ticks.

#### `run <program> [args...]` / `hello` / `<command> [args...]`
- **Syntax**: `run <name_or_path> [args...]` or `hello` or `<program_in_PATH> [args...]`
- **Description**: Resolves an ELF32 binary via `$PATH` (default `/bin`) or explicit VFS path (relative to the current task cwd), spawns it with the supplied arguments as `argv` and current shell variables as `envp`, waits for completion, and returns its exit code. Unrecognized shell commands also fall back to `$PATH` lookup with their arguments. Use `run demo alpha beta` to execute the libc/COW/cwd/pipe/exec self-test.

#### `sudo <command> [args...]`
- **Syntax**: `sudo <command> [args...]`
- **Description**: Executes `<command>` directly in the current kernel shell context.

#### `vmm [info|test|map|fault]`
- **Syntax**: `vmm [info|test|map <virt_hex> <phys_hex>|fault]`
- **Description**:
  - `vmm` / `vmm info`: Displays `CR3`, identity-mapped range (`64 MB`), demand-paging range (`0xC0000000..0xC1000000`), and fault count.
  - `vmm test`: Runs automated identity-mapping, demand-paging (`0xC0002000`), and dynamic map/unmap checks.
  - `vmm map <virt_hex> <phys_hex>`: Maps a 4 KB virtual page to a physical frame with writable permissions.
  - `vmm fault`: Intentionally reads unmapped `0xDEAD0000` to test ISR 14 Page Fault handling.

#### `syscall`
- **Syntax**: `syscall`
- **Description**: Invokes `int 0x80` from kernel context to test `SYS_WRITE` and `SYS_GETPID`.

#### `panic [message]` / `reboot` / `exit` / `quit`
- **Syntax**: `panic [message]`, `reboot`, `exit`, `quit`
- **Description**:
  - `panic`: Triggers a Rust `panic!()` to verify the crash screen and halt loop.
  - `reboot`: Resets the CPU via the 8042 keyboard controller (`0xFE` to port `0x64`) with triple-fault fallback.
  - `exit` / `quit`: Prints a notice that the kernel shell cannot exit (`reboot` to restart).

---

### File & Directory Management (VFS / NyxFS)

#### `pwd` / `cd [dir|-]`
- **Syntax**: `pwd` or `cd [directory|-]`
- **Description**: Prints or changes the current working directory. `cd` with no arguments navigates to `$HOME` (`/`), and `cd -` switches back to `$OLDPWD`.

#### `mkdir [-p] <directory>` / `rmdir <dir>`
- **Syntax**: `mkdir [-p] <directory>` or `rmdir <empty-directory>`
- **Description**: Creates a directory (with `-p` creating missing parent directories) or removes an empty directory.

#### `ls [path] [-p|-1]`
- **Syntax**: `ls [path] [-p|-1]`
- **Description**: Lists directory entries or file metadata. In Unified Rich-Canvas mode, renders clickable `[DIR]`, `[ELF]`, and `[FILE]` chips (Left-click opens/executes; Right-click opens `hex` or `stat`). Pass `-p`, `-1`, or pipe output for plain text.

#### `cp <src> <dst>` / `mv <src> <dst>` / `rm <file>` / `stat <path>`
- **Syntax**: `cp <src> <dst>`, `mv <src> <dst>`, `rm <file>`, `stat <path>`
- **Description**: Copies, moves/renames, deletes files, or prints inode path, type, and byte size.

#### `cat [file...]` / `touch <file>` / `write <file> <text>`
- **Syntax**: `cat [file...]`, `touch <file>`, `write <file> <text...>`
- **Description**:
  - `cat`: Displays one or more VFS files (or piped stdin when given no args or `-`).
  - `touch`: Creates an empty file if it does not already exist.
  - `write`: Creates or overwrites `<file>` with the provided text.

#### `mway <filename>`
- **Syntax**: `mway <filename>`
- **Description**: Opens the full-screen visual text editor (`Ctrl+S` save, `Ctrl+Q` exit).

---

### Shell Environment, Scripting & Text Filters

#### `env` / `export [VAR=VAL ...]` / `unset <VAR...>`
- **Syntax**: `env`, `export [VAR[=VAL]...]`, `unset <VAR...>`
- **Description**: Lists, defines/updates, or removes shell environment variables (`PATH`, `HOME`, `PWD`, `OLDPWD`, `USER`, `HOSTNAME`, etc.).

#### `alias [NAME=CMD ...]` / `unalias <NAME...>`
- **Syntax**: `alias [NAME=VALUE...]`, `unalias <NAME...>`
- **Description**: Defines, lists, or removes command aliases expanded before pipeline execution.

#### `true` / `false` / `test <expr>` / `[ <expr> ]`
- **Syntax**: `true`, `false`, `test [!] <expr>`, `[ [!] <expr> ]`
- **Description**: Evaluates exit status (`0` for success, `1` for failure, `2` for syntax error) for use with `&&` / `||`. Supports file tests (`-e`, `-f`, `-d`, `-s`), string tests (`-z`, `-n`, `=`, `==`, `!=`), and integer comparisons (`-eq`, `-ne`, `-lt`, `-le`, `-gt`, `-ge`).

#### `grep` / `head` / `tail` / `wc` / `sort` / `uniq` / `tee`
All filters read from `[file]` or piped stdin (`|`, `<`):
- `grep [-i] [-v] [-n] [-c] <pattern> [file]`: Search lines (`-i` ignore case, `-v` invert match, `-n` line numbers, `-c` match count).
- `head [-n N | -N] [file]`: Output first `N` lines (default `10`).
- `tail [-n N | -N] [file]`: Output last `N` lines (default `10`).
- `wc [-l] [-w] [-c] [file]`: Count lines (`-l`), words (`-w`), and bytes (`-c`).
- `sort [-r] [-u] [file]`: Sort lines (`-r` reverse, `-u` deduplicate).
- `uniq [-c] [-i] [file]`: Collapse adjacent duplicate lines (`-c` prefix counts, `-i` ignore case).
- `tee [-a] <file>`: Echo piped stdin to stdout while writing (or `-a` appending) to `<file>`.

---

### Networking Commands

#### `ifconfig` / `netinfo`
- **Syntax**: `ifconfig [eth0]` or `ifconfig set <ip> <netmask> <gateway>`
- **Description**: Displays `eth0` link/IP/MAC/traffic statistics or updates static network configuration (persisted to `/etc/network.conf`).

#### `dhcp` / `dns <host>` / `nslookup <host>` / `ping <target>`
- **Syntax**: `dhcp`, `dns <domain>`, `nslookup <domain>`, `ping <host_or_ip>`
- **Description**: Performs DHCP DORA lease acquisition, UDP port 53 DNS resolution, or 4-packet ICMP Echo requests with RTT reporting.

#### `arp [-a|-c]` / `netstat`
- **Syntax**: `arp [-a|-c]`, `netstat`
- **Description**: Displays/flushes the ARP cache (`-a`/`-c`) or prints interface, socket, and protocol counters.

#### `curl <url>` / `fetch <url>` / `httpd [port]` / `nc [-u] <ip> <port>`
- **Syntax**: `curl <url>`, `httpd [port]`, `nc [-u] <ip> <port>`
- **Description**: Fetches HTTP content over TCP, launches the embedded HTTP status server (default port `80`), or transmits raw TCP/UDP (`-u`) payloads.

---

### Hardware & Rust Drivers

Implemented in `rust/src/commands/drivers.rs` and available in both the Ring 0 fallback shell and Ring 3 `/bin/nsh` (via `SYS_KERNEL_EXEC`). See [Rust Device Drivers](../drivers/README.md) for architecture details.

#### `lspci`
- **Syntax**: `lspci`
- **Description**: Lists all PCI functions discovered by `drivers::pci` with bus/slot/function, vendor:device ID, class name, IRQ line, and BAR0/BAR5 base address.

#### `drivers`
- **Syntax**: `drivers`
- **Description**: Shows initialization status (`[ACTIVE]` / `[ABSENT]`) for the pure-Rust `e1000`, `ahci`, and `sb16` drivers alongside the currently active network backend (`e1000`, `rtl8139`, or `none`).

#### `e1000`
- **Syntax**: `e1000`
- **Description**: Displays Intel 8254x (`e1000`) PCI location, BAR0 MMIO base, IRQ line, link status (`UP`/`DOWN`), MAC address, and RX/TX packet/byte counters.

#### `ahci [info | read <drive_idx> <lba>]`
- **Syntax**: `ahci`, `ahci info`, or `ahci read <drive_idx> <lba>`
- **Description**: Displays AHCI controller registers (`ABAR`, version, `CAP`, `PI`) and detected SATA drives (port, model string, sector count, size). With `read`, performs a real 512-byte DMA read (`READ DMA EXT`) from the specified drive index and LBA and prints a 64-byte hex preview.

#### `sb16 [info | beep [freq_hz] [ms] | demo]`
- **Syntax**: `sb16`, `sb16 info`, `sb16 beep [freq_hz] [ms]`, or `sb16 demo`
- **Description**: Displays Sound Blaster 16 DSP version, base I/O port, IRQ/DMA channels, `< 16 MiB` DMA buffer address, and IRQ count. `beep` plays a generated triangle-wave tone (defaults: `440` Hz, `200` ms) over 16-bit DMA Channel 5, and `demo` plays a 4-note chime.

---

### Unified Rich-Canvas, Graphics & Utilities

#### `canvas [subcommand]`
- **Syntax**: `canvas [status|demo|on|off|palette|chart <k:v...>|hex <file> [off]|img <file.ppm>|clear]`
- **Description**: Controls and showcases the [Unified Rich-Canvas Terminal](rich-canvas.md) with inline TrueColor gauges, bar charts, waveform sparklines, clickable action chips, color swatches, hex inspector, and Netpbm `P3`/`P6` PPM image rendering.

#### `hex <file> [offset]`
- **Syntax**: `hex <file> [offset]`
- **Description**: Shorthand for `canvas hex <file> [offset]`. Renders a color-coded 256-byte hex + ASCII inspector card with clickable `[Prev]`, `[Next]`, and `[Open in mway]` chips.

#### `mouse [test]` / `paint`
- **Syntax**: `mouse [test]`, `paint`
- **Description**: Reports PS/2 mouse coordinates/button state, runs an interactive pointer test (`q`/`ESC` to exit), or launches the mouse drawing canvas.

#### `color <fg> <bg>` / `clear` / `echo [-n] <text>` / `calc <a op b>`
- **Syntax**: `color <0..15> <0..15>`, `clear`, `echo [-n] <text...>`, `calc <num1> <+|-|*|/|%> <num2>`
- **Description**: Changes console colors, clears the screen, prints text (omitting trailing newline with `-n`), or evaluates 32-bit integer arithmetic.
