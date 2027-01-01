# NyxaraOS Commands

Documentation for NyxaraOS built-in shell commands.

> Note: The VFS is currently RAM-based. Files and directories do not persist across reboots.

## Help and System Information

### `help`

```text
help
```

Displays the list of built-in shell commands.

### `about`

```text
about
```

Displays general information about NyxaraOS, the kernel architecture, and system components.

### `sysinfo`

```text
sysinfo
```

Displays CPU status, protected mode, PIT, interrupt, and serial port information.

### `free` / `meminfo`

```text
free
meminfo
```

Displays physical memory usage, heap status, paging, CR3, mapped pages, and demand paging.

### `uptime`

```text
uptime
```

Displays system uptime since boot.

### `date`

```text
date
```

Displays the current date from RTC/CMOS.

### `time`

```text
time
```

Displays the current time from RTC/CMOS.

### `clear`

```text
clear
```

Clears the terminal screen.

## Directories and Filesystem

### `pwd`

```text
pwd
```

Displays the current working directory.

Example:

```text
nyxara /projects > pwd
/projects
```

### `cd`

```text
cd <directory>
```

Changes to another directory. Supports absolute paths, relative paths, `.`, and `..`.

Example:

```text
cd /
cd projects
cd ./src
cd ..
cd /etc
```

With no argument, `cd` returns to root `/`.

### `mkdir`

```text
mkdir <directory>
```

Creates a new directory. The parent directory must already exist.

Example:

```text
mkdir projects
mkdir projects/src
```

### `rm`

```text
rm <file>
```

Removes a file. This command does not remove directories and does not support recursive deletion.

### `rmdir`

```text
rmdir <empty-directory>
```

Removes an empty directory. Root, the current directory, and directories that still contain files cannot be removed.

### `cp`

```text
cp <source> <destination>
```

Copies a file to a new path. The command rejects an existing destination to avoid accidentally overwriting data. If the destination is a directory, the source filename is used inside that directory.

### `mv`

```text
mv <source> <destination>
```

Moves or renames a file. The command rejects an existing destination and only operates on files.

### `stat`

```text
stat <path>
```

Displays the canonical path, inode type, and size of the given path.

### `ls`

```text
ls [path]
```

Lists the contents of a directory. If no path is given, the command lists the current directory.

Example:

```text
ls
ls /
ls /etc
ls ..
```

Directories are marked with `<DIR>`.

### `cat`

```text
cat <file>
```

Displays the contents of a text file. If the file contains non-text data, its contents are displayed in hexadecimal format.

Example:

```text
cat readme.txt
cat /etc/network.conf
```

### `touch`

```text
touch <file>
```

Creates an empty file. If the file already exists, its contents are truncated.

Example:

```text
touch notes.txt
touch projects/notes.txt
```

### `write`

```text
write <file> <text>
```

Writes text to a file and appends a newline at the end.

Example:

```text
write notes.txt Hello Nyxara
cat notes.txt
```

### `mway`

```text
mway <file>
```

Opens a file using NyxaraOS's built-in full-screen text editor.

Main editor shortcuts:

| Shortcut | Function |
|---|---|
| `Ctrl+S` | Save file |
| `Ctrl+Q` | Exit editor |
| `Shift+Arrow` | Select text |
| `Shift+Home` | Select to start of line |
| `Shift+End` | Select to end of line |
| `Backspace` / `Delete` | Delete selection |
| `Ctrl+Arrow` | Move by word |
| `Alt+Backspace` | Delete previous word |
| `Alt+Delete` | Delete next word |

## Shell and Basic Utilities

### `echo`

```text
echo <text>
```

Prints text to the terminal.

Example:

```text
echo Hello Nyxara
```

### `color`

```text
color <foreground> <background>
```

Changes the terminal foreground and background colors. Color values are in the range `0..15`.

Example:

```text
color 15 0
color 14 1
```

### `calc`

```text
calc <a op b>
```

Evaluates an integer arithmetic expression.

Example:

```text
calc 10 + 5
calc 8 * 4
```

### `history`

Command history is stored internally in `.nyxara_history` via the VFS. Navigate history using the `Up` and `Down` keys.

`Ctrl+R` is used to search previous commands based on the text currently in the line editor.

### `syscall`

```text
syscall
```

Runs a test of Unix `int 0x80` system calls, including `write` and `getpid`.

### `reboot`

```text
reboot
```

Restarts the system via the 8042 keyboard controller.

### `panic`

```text
panic [message]
```

Intentionally triggers a kernel panic to test the panic handler.

Example:

```text
panic test page fault
```

Use only for debugging.

### `lalaufetch`

```text
lalaufetch
```

Displays a `fastfetch`-style system summary, including uptime, physical-frame allocator usage, paging status, active framebuffer resolution, and real CPU identity (vendor string and brand string from CPUID, e.g. `QEMU Virtual CPU version 2.5+`).

## Networking

### `ifconfig` / `netinfo`

```text
ifconfig
ifconfig eth0
ifconfig set <ip> <netmask> <gateway>
netinfo
```

Displays the status of the RTL8139 `eth0` interface, IP address, netmask, gateway, DNS, MAC address, and packet statistics.

Example:

```text
ifconfig eth0
ifconfig set 192.168.1.20 255.255.255.0 192.168.1.1
```

### `dhcp`

```text
dhcp
```

Requests network configuration automatically via DHCP.

### `dns` / `nslookup`

```text
dns <hostname>
nslookup <hostname>
```

Resolves a hostname to an IPv4 address via DNS.

Example:

```text
dns example.com
```

### `ping`

```text
ping <host>
```

Sends ICMP echo requests to a hostname or IPv4 address.

Example:

```text
ping 8.8.8.8
ping example.com
```

### `arp`

```text
arp
arp -a
arp -c
arp clear
```

Displays or clears the ARP cache.

- `arp` and `arp -a`: display the ARP table.
- `arp -c` and `arp clear`: remove all ARP entries.

### `netstat`

```text
netstat
```

Displays interface status, traffic statistics, TCP socket count, and ARP entry count.

### `curl` / `fetch`

```text
curl <url>
fetch <url>
```

Fetches content over HTTP using the NyxaraOS network stack.

Example:

```text
curl http://example.com/
```

### `httpd`

```text
httpd [port]
```

Runs a simple HTTP server inside the kernel. The default port is `8080`.

Example:

```text
httpd
httpd 8000
```

Press `Ctrl+C` to stop the server.

### `nc`

```text
nc [-u] <ip> <port>
```

Runs a Netcat client to send payloads over TCP or UDP.

Example:

```text
nc 192.168.1.10 9000
nc -u 192.168.1.10 9000
```

## Memory and Kernel Debugging

### `vmm`

```text
vmm <subcommand>
```

Manages and tests the Virtual Memory Manager.

Available subcommands:

```text
vmm info
vmm status
vmm test
vmm map <virtual_address> <physical_address>
vmm fault
```

- `vmm info` / `vmm status`: displays paging status, CR3, mapped pages, and demand paging.
- `vmm test`: runs paging and demand paging tests.
- `vmm map`: maps a virtual address to a physical address.
- `vmm fault`: intentionally triggers a page fault.

Use `vmm map` and `vmm fault` only for kernel debugging.

## Interactive Devices

### `mouse`

```text
mouse
mouse test
```

Displays PS/2 mouse hardware status. The `test` mode interactively displays pointer position and button state.

Press `q` or `Esc` to exit test mode.

### `paint`

```text
paint
```

Opens a simple drawing canvas using the mouse.

- Move the mouse to draw.
- Use the buttons and shortcuts shown on the canvas to pick colors or clear the screen.
- Press `q` or `Esc` to exit.

## Userland Program Execution

### `hello`

```text
hello
```

Executes the native `/bin/hello` program compiled from the NyxC programming language (`NyxC/hello.nyx`). The program runs in Ring 3 (userland) at virtual address `0x04000000` and prints its output string directly to the console.

Example:

```text
nyxara / > hello
Hello from NyxC on NyxaraOS!
```

### `run`

```text
run <program> [args...]
```

Executes a userland ELF binary from the `/bin/` directory (or an explicit path) with the given arguments and the current shell environment as `argv`/`envp`, along with verbose PID and exit code status.

Example:

```text
nyxara / > run hello
Started 'hello' (pid 2), waiting for exit...
Hello from NyxC on NyxaraOS!
'hello' finished with exit code 0.
```

## Line Editor Shell Shortcuts

| Shortcut | Function |
|---|---|
| `Up` / `Down` | Navigate command history |
| `Left` / `Right` | Move cursor |
| `Ctrl+Left` / `Ctrl+Right` | Move cursor by word |
| `Shift+Left` / `Shift+Right` | Select text |
| `Shift+Home` / `Shift+End` | Select to line boundaries |
| `Alt+Backspace` | Delete previous word |
| `Alt+Delete` | Delete next word |
| `Ctrl+A` / `Home` | Jump to start of line |
| `Ctrl+E` / `End` | Jump to end of line |
| `Ctrl+U` | Delete entire line |
| `Ctrl+K` | Delete from cursor to end of line |
| `Ctrl+W` | Delete previous word |
| `Ctrl+L` | Clear screen and redraw input |
| `Ctrl+R` | Reverse history search |
| `Tab` | Command/file completion |
| `Ctrl+C` | Cancel current input |

## Command Aliases

| Alias | Primary Command |
|---|---|
| `meminfo` | `free` |
| `netinfo` | `ifconfig` |
| `nslookup` | `dns` |
| `fetch` | `curl` |

If a command is unrecognized, the shell displays an error message and suggests using `help`.
