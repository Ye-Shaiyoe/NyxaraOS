# ==============================================================================
# NyxaraOS Build Configuration
# Included by top-level Makefile
# ==============================================================================

# Toggle building C/ASM userland ELF programs embedded into initrd
BUILD_USERLAND ?= 1

# Optimization level shared between C and Rust builds (0, 1, 2, 3, s)
ENABLE_OPTIMIZE ?= 2

# Userland C programs built from userland/<name>.c with libc/
# Adding a new C utility only requires adding its stem here.
USER_C_PROGS := demo hello echo pwd cat wc env

# Userland Rust (no_std) programs built from userland/rust/<name>.rs with nyxrt.rs
# Adding a new Rust utility only requires adding its stem here.
USER_RUST_PROGS := rhello rstat rhead
