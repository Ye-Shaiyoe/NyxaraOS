# ==============================================================================
# Nyxara OS - Makefile
# Hybrid C and Rust Operating System Build System
# ==============================================================================

export PATH := /home/akrom/.cargo/bin:/home/akrom/.local/bin:$(PATH)

# Toolchain
ASM      := nasm
CC       := gcc
LD       := ld
OBJCOPY  := objcopy
RUSTC    := rustc

# Directories
BUILD_DIR := build
BOOT_DIR  := boot
CFG_DIR   := config
INC_DIR   := include
HAL_DIR   := hal
KERN_DIR  := kernel
RUST_DIR  := rust
USER_DIR  := userland
LIBC_DIR  := libc

# Load centralized build options (BUILD_USERLAND, ENABLE_OPTIMIZE, USER_C_PROGS)
-include $(CFG_DIR)/build.mk
BUILD_USERLAND  ?= 1
ENABLE_OPTIMIZE ?= 2
USER_C_PROGS    ?= demo
USER_RUST_PROGS ?=

# Target Files
OS_IMAGE   := nyxara.img
DISK_IMG   := nyxara_disk.img
BOOT_BIN   := $(BUILD_DIR)/boot.bin
KERNEL_BIN := $(BUILD_DIR)/kernel.bin
KERNEL_ELF := $(BUILD_DIR)/kernel.elf
RUST_LIB   := $(BUILD_DIR)/libnyxara_rust.a
USER_C_ELFS    := $(patsubst %,$(BUILD_DIR)/%.elf,$(USER_C_PROGS))
USER_RUST_ELFS := $(patsubst %,$(BUILD_DIR)/%.elf,$(USER_RUST_PROGS))
ifeq ($(BUILD_USERLAND),1)
USER_ELFS  := $(BUILD_DIR)/forktest.elf $(USER_C_ELFS) $(USER_RUST_ELFS) $(BUILD_DIR)/nsh.elf
else
USER_ELFS  :=
endif
LIBC_HEADERS := $(shell find $(LIBC_DIR)/include -name '*.h') $(shell find $(INC_DIR)/uapi -name '*.h')
LIBC_OBJS := $(BUILD_DIR)/libc_crt0.o \
             $(BUILD_DIR)/libc_crt0_c.o \
             $(BUILD_DIR)/libc_syscall.o \
             $(BUILD_DIR)/libc_string.o \
             $(BUILD_DIR)/libc_stdio.o

# Flags
ASM_FLAGS  := -f elf32
C_FLAGS    := -m32 -mno-sse -mno-mmx -mno-sse2 -ffreestanding -fno-pie \
              -fno-stack-protector -fno-builtin -nostdlib -nostdinc \
              -Wall -Wextra -O$(ENABLE_OPTIMIZE) -I$(HAL_DIR) -I$(CFG_DIR) -I$(INC_DIR) -c
USER_CFLAGS := -m32 -mno-sse -mno-mmx -mno-sse2 -ffreestanding -fno-pie \
               -fno-stack-protector -fno-builtin -fno-asynchronous-unwind-tables \
               -fno-unwind-tables -nostdlib -nostdinc -Wall -Wextra \
               -O$(ENABLE_OPTIMIZE) -I$(LIBC_DIR)/include -I$(INC_DIR) -c
RUST_TARGET:= i686-unknown-linux-gnu
RUST_FLAGS := --target $(RUST_TARGET) --crate-type staticlib -C panic=abort \
              -C relocation-model=static -C opt-level=$(ENABLE_OPTIMIZE) \
              -C llvm-args=-stackrealign
LD_FLAGS   := -m elf_i386 -T linker.ld -nostdlib

# C Objects
C_OBJS := $(BUILD_DIR)/string.o \
          $(BUILD_DIR)/io.o \
          $(BUILD_DIR)/vga.o \
          $(BUILD_DIR)/gdt.o \
          $(BUILD_DIR)/idt.o \
          $(BUILD_DIR)/isr.o \
          $(BUILD_DIR)/timer.o \
          $(BUILD_DIR)/keyboard.o \
          $(BUILD_DIR)/serial.o \
          $(BUILD_DIR)/pci.o \
          $(BUILD_DIR)/rtl8139.o \
          $(BUILD_DIR)/rtc.o \
          $(BUILD_DIR)/fb.o \
          $(BUILD_DIR)/mouse.o \
          $(BUILD_DIR)/ata.o \
          $(BUILD_DIR)/acpi.o \
          $(BUILD_DIR)/kmain.o

# Rust Source Files
RUST_SRCS := $(shell find $(RUST_DIR)/src fs drivers -name '*.rs')

# Default Target
all: $(OS_IMAGE) $(DISK_IMG)

.PHONY: test test-line-editor test-vfs test-shell test-canvas

test: test-line-editor test-vfs test-shell test-canvas

test-line-editor: | $(BUILD_DIR)
	$(RUSTC) --edition 2021 --test tests/line_editor_test.rs -o $(BUILD_DIR)/line_editor_tests
	$(BUILD_DIR)/line_editor_tests

test-vfs: | $(BUILD_DIR)
	$(RUSTC) --edition 2021 --test tests/vfs_test.rs -o $(BUILD_DIR)/vfs_tests
	$(BUILD_DIR)/vfs_tests

test-shell: | $(BUILD_DIR)
	$(RUSTC) --edition 2021 --test tests/shell_test.rs -o $(BUILD_DIR)/shell_tests
	$(BUILD_DIR)/shell_tests

test-canvas: | $(BUILD_DIR)
	$(RUSTC) --edition 2021 --test tests/canvas_test.rs -o $(BUILD_DIR)/canvas_tests
	$(BUILD_DIR)/canvas_tests

# Ensure build directory exists
$(BUILD_DIR):
	mkdir -p $(BUILD_DIR)

# 1. Build MBR Bootloader (16-bit binary)
$(BOOT_BIN): $(BOOT_DIR)/boot.asm | $(BUILD_DIR)
	$(ASM) -f bin $< -o $@

# 2. Build Assembly Kernel Entry and ISR Trampolines
$(BUILD_DIR)/kernel_entry.o: $(BOOT_DIR)/kernel_entry.asm | $(BUILD_DIR)
	$(ASM) $(ASM_FLAGS) $< -o $@

# 3. Build C HAL Driver Objects
$(BUILD_DIR)/string.o: $(HAL_DIR)/string.c $(HAL_DIR)/types.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

$(BUILD_DIR)/io.o: $(HAL_DIR)/io.c $(HAL_DIR)/io.h $(HAL_DIR)/types.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@
$(BUILD_DIR)/vga.o: $(HAL_DIR)/vga.c $(HAL_DIR)/vga.h $(HAL_DIR)/io.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

$(BUILD_DIR)/gdt.o: $(HAL_DIR)/gdt.c $(HAL_DIR)/gdt.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

$(BUILD_DIR)/idt.o: $(HAL_DIR)/idt.c $(HAL_DIR)/idt.h $(HAL_DIR)/io.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

$(BUILD_DIR)/isr.o: $(HAL_DIR)/isr.c $(HAL_DIR)/isr.h $(HAL_DIR)/vga.h $(HAL_DIR)/io.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

$(BUILD_DIR)/timer.o: $(HAL_DIR)/timer.c $(HAL_DIR)/timer.h $(HAL_DIR)/isr.h $(HAL_DIR)/io.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

$(BUILD_DIR)/keyboard.o: $(HAL_DIR)/keyboard.c $(HAL_DIR)/keyboard.h $(HAL_DIR)/isr.h $(HAL_DIR)/io.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

$(BUILD_DIR)/serial.o: $(HAL_DIR)/serial.c $(HAL_DIR)/serial.h $(HAL_DIR)/io.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

$(BUILD_DIR)/pci.o: $(HAL_DIR)/pci.c $(HAL_DIR)/pci.h $(HAL_DIR)/io.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

$(BUILD_DIR)/rtl8139.o: $(HAL_DIR)/rtl8139.c $(HAL_DIR)/rtl8139.h $(HAL_DIR)/pci.h $(HAL_DIR)/isr.h $(HAL_DIR)/io.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

$(BUILD_DIR)/rtc.o: $(HAL_DIR)/rtc.c $(HAL_DIR)/rtc.h $(HAL_DIR)/io.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

$(BUILD_DIR)/fb.o: $(HAL_DIR)/fb.c $(HAL_DIR)/fb.h $(HAL_DIR)/serial.h $(HAL_DIR)/types.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

$(BUILD_DIR)/mouse.o: $(HAL_DIR)/mouse.c $(HAL_DIR)/mouse.h $(HAL_DIR)/io.h $(HAL_DIR)/isr.h $(HAL_DIR)/serial.h $(HAL_DIR)/types.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

$(BUILD_DIR)/ata.o: $(HAL_DIR)/ata.c $(HAL_DIR)/ata.h $(HAL_DIR)/io.h $(HAL_DIR)/serial.h $(HAL_DIR)/types.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

# 4. Build C Kernel Modules
$(BUILD_DIR)/acpi.o: $(KERN_DIR)/acpi.c $(KERN_DIR)/acpi.h $(HAL_DIR)/io.h $(HAL_DIR)/serial.h $(HAL_DIR)/types.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

$(BUILD_DIR)/kmain.o: $(KERN_DIR)/kmain.c $(KERN_DIR)/acpi.h $(HAL_DIR)/hal.h $(CFG_DIR)/nyxara.h | $(BUILD_DIR)
	$(CC) $(C_FLAGS) $< -o $@

# 5. Build Userland ELF Programs
$(BUILD_DIR)/forktest.elf: $(USER_DIR)/forktest.asm $(USER_DIR)/user.ld | $(BUILD_DIR)
	$(ASM) -f elf32 $< -o $(BUILD_DIR)/forktest.o
	$(LD) -m elf_i386 -T $(USER_DIR)/user.ld -nostdlib -o $@ $(BUILD_DIR)/forktest.o

$(BUILD_DIR)/libc_crt0.o: $(LIBC_DIR)/crt0.asm | $(BUILD_DIR)
	$(ASM) $(ASM_FLAGS) $< -o $@

$(BUILD_DIR)/libc_crt0_c.o: $(LIBC_DIR)/crt0.c $(LIBC_HEADERS) | $(BUILD_DIR)
	$(CC) $(USER_CFLAGS) $< -o $@

$(BUILD_DIR)/libc_syscall.o: $(LIBC_DIR)/syscall.c $(LIBC_HEADERS) | $(BUILD_DIR)
	$(CC) $(USER_CFLAGS) $< -o $@

$(BUILD_DIR)/libc_string.o: $(LIBC_DIR)/string.c $(LIBC_HEADERS) | $(BUILD_DIR)
	$(CC) $(USER_CFLAGS) $< -o $@

$(BUILD_DIR)/libc_stdio.o: $(LIBC_DIR)/stdio.c $(LIBC_HEADERS) | $(BUILD_DIR)
	$(CC) $(USER_CFLAGS) $< -o $@

$(BUILD_DIR)/user_%.o: $(USER_DIR)/%.c $(LIBC_HEADERS) | $(BUILD_DIR)
	$(CC) $(USER_CFLAGS) $< -o $@

$(USER_C_ELFS): $(BUILD_DIR)/%.elf: $(LIBC_OBJS) $(BUILD_DIR)/user_%.o $(USER_DIR)/user.ld | $(BUILD_DIR)
	$(LD) -m elf_i386 -T $(USER_DIR)/user.ld -nostdlib -o $@ $(LIBC_OBJS) $(BUILD_DIR)/user_$*.o

USER_RUST_FLAGS := --target $(RUST_TARGET) --crate-type staticlib -C panic=abort \
                    -C relocation-model=static -C opt-level=s -C debuginfo=0 \
                    -C codegen-units=1 -C llvm-args=-stackrealign

$(BUILD_DIR)/rust_user_%.a: $(USER_DIR)/rust/%.rs $(USER_DIR)/rust/nyxrt.rs $(RUST_DIR)/src/uapi.rs | $(BUILD_DIR)
	$(RUSTC) --edition 2021 $(USER_RUST_FLAGS) $< -o $@

$(USER_RUST_ELFS): $(BUILD_DIR)/%.elf: $(BUILD_DIR)/rust_user_%.a $(USER_DIR)/user.ld | $(BUILD_DIR)
	$(LD) -m elf_i386 -T $(USER_DIR)/user.ld -nostdlib --gc-sections -s -u _start -o $@ $<

$(BUILD_DIR)/rust_user_nsh.a: $(USER_DIR)/sh/main.rs $(USER_DIR)/sh/parser.rs $(USER_DIR)/sh/state.rs $(USER_DIR)/rust/nyxrt.rs $(RUST_DIR)/src/uapi.rs $(RUST_DIR)/src/line_editor.rs | $(BUILD_DIR)
	$(RUSTC) --edition 2021 $(USER_RUST_FLAGS) $< -o $@

$(BUILD_DIR)/nsh.elf: $(BUILD_DIR)/rust_user_nsh.a $(USER_DIR)/user.ld | $(BUILD_DIR)
	$(LD) -m elf_i386 -T $(USER_DIR)/user.ld -nostdlib --gc-sections -s -u _start -o $@ $<

# Automatically compile all .nyx files and generate initrd.rs
.PHONY: generate-initrd
generate-initrd: $(USER_ELFS) | $(BUILD_DIR)
	python3 tools/generate_initrd.py

# 6. Build Rust Static Library
$(RUST_LIB): $(RUST_SRCS) generate-initrd $(RUST_DIR)/Cargo.toml Makefile | $(BUILD_DIR)
	$(RUSTC) $(RUST_FLAGS) $(RUST_DIR)/src/lib.rs -o $@

# 7. Link Assembly, C HAL, and Rust staticlib into Kernel ELF
$(KERNEL_ELF): $(BUILD_DIR)/kernel_entry.o $(C_OBJS) $(RUST_LIB) linker.ld
	$(LD) $(LD_FLAGS) $(BUILD_DIR)/kernel_entry.o $(C_OBJS) $(RUST_LIB) -o $@

# 8. Convert Kernel ELF to Raw Flat Binary
$(KERNEL_BIN): $(KERNEL_ELF)
	$(OBJCOPY) -O binary $< $@

# 9. Create Floppy Disk Image (1.44MB)
$(OS_IMAGE): $(BOOT_BIN) $(KERNEL_BIN)
	cat $(BOOT_BIN) $(KERNEL_BIN) > $(OS_IMAGE)
	@SIZE=$$(stat -c%s $(OS_IMAGE)); \
	if [ $$SIZE -gt 1474560 ]; then \
		echo "ERROR: $(OS_IMAGE) raw size ($$SIZE bytes) exceeds 1.44 MB floppy limit (1474560 bytes)!"; \
		exit 1; \
	fi; \
	echo ">>> Raw image size: $$SIZE / 1474560 bytes ($$((1474560 - $$SIZE)) bytes free)"
	truncate -s 1474560 $(OS_IMAGE)
	@echo "\n>>> Nyxara OS Image successfully built: $(OS_IMAGE) (1.44 MB) <<<\n"

# 10. Create Persistent NyxFS Virtual Hard Disk (1.44MB)
$(DISK_IMG):
	dd if=/dev/zero of=$(DISK_IMG) bs=512 count=2880
	@echo "\n>>> Created persistent storage image: $(DISK_IMG) (1.44 MB) <<<\n"

QEMU_DRIVES := -drive file=$(OS_IMAGE),format=raw,index=0,media=disk -drive file=$(DISK_IMG),format=raw,index=1,media=disk
QEMU_NET    := -netdev user,id=net0 -device rtl8139,netdev=net0
QEMU_VGA    := -vga std
QEMU_EXTRA_DRIVERS := -netdev user,id=net1 -device e1000,netdev=net1 \
                      -device ich9-ahci,id=ahci \
                      -drive id=sata0,file=$(DISK_IMG),if=none,format=raw,snapshot=on \
                      -device ide-hd,drive=sata0,bus=ahci.0 \
                      -device sb16

# Run in QEMU (GUI)
run: $(OS_IMAGE) $(DISK_IMG)
	qemu-system-i386 $(QEMU_DRIVES) $(QEMU_VGA) $(QEMU_NET)

# Run in QEMU with E1000, SATA AHCI, and Sound Blaster 16 enabled
run-drivers: $(OS_IMAGE) $(DISK_IMG)
	qemu-system-i386 $(QEMU_DRIVES) $(QEMU_VGA) $(QEMU_EXTRA_DRIVERS)

# Run in QEMU with E1000, SATA AHCI, and SB16 + serial stdio
run-drivers-serial: $(OS_IMAGE) $(DISK_IMG)
	qemu-system-i386 $(QEMU_DRIVES) $(QEMU_VGA) -serial stdio $(QEMU_EXTRA_DRIVERS)

# Run in QEMU with Serial output directed to terminal stdio
run-serial: $(OS_IMAGE) $(DISK_IMG)
	qemu-system-i386 $(QEMU_DRIVES) $(QEMU_VGA) -serial stdio $(QEMU_NET)

# Run in QEMU with Curses text console mode
run-curses: $(OS_IMAGE) $(DISK_IMG)
	qemu-system-i386 $(QEMU_DRIVES) -curses $(QEMU_NET)

# Run in QEMU with GDB Debug Server (waiting on port 1234)
debug: $(OS_IMAGE) $(DISK_IMG)
	qemu-system-i386 $(QEMU_DRIVES) -s -S -serial stdio $(QEMU_NET)

# Clean build artifacts (keeps nyxara_disk.img intact for persistence)
clean:
	rm -rf $(BUILD_DIR) $(OS_IMAGE) *.bin *.o akromos.img

# Wipe persistent disk image
clean-disk:
	rm -f $(DISK_IMG)

.PHONY: all run run-drivers run-drivers-serial run-serial run-curses debug clean clean-disk