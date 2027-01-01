# CPU Identification (`rust/src/cpu.rs`)

A small module for processor identification via the `CPUID` instruction, used by `lalaufetch` and available to other kernel components.

## API

| Function | Return | Description |
| --- | --- | --- |
| `available()` | `bool` | Detects CPUID support by toggling the EFLAGS ID bit (bit 21) via `pushfd`/`popfd`; the flags are restored to their original state. |
| `vendor_string()` | `Option<String>` | 12-byte vendor string from leaf `0x0` (`EBX:EDX:ECX` registers), e.g. `GenuineIntel`. |
| `brand_string()` | `Option<String>` | 48-byte processor brand string from leaves `0x80000002..0x80000004`, e.g. `QEMU Virtual CPU version 2.5+`. Returns `None` if CPUID is unavailable or the maximum extended leaf is below `0x80000004`. |

## Notes

- Inline assembly uses Intel syntax matching the `i686-unknown-linux-gnu` target (static relocation, so `ebx` is safe to use as an operand).
- There is no global state; each call executes `CPUID` again (a cheap operation whose result depends on the physical CPU).
