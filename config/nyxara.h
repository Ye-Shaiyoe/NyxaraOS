#ifndef NYXARA_CONFIG_H
#define NYXARA_CONFIG_H

/*
 * NyxaraOS centralized C configuration constants.
 *
 * Keep memory addresses synchronized with:
 *   - linker.ld
 *   - boot/kernel_entry.asm
 *   - rust/src/config.rs
 */

/* Memory layout (bytes) */
#define NYX_KERNEL_BASE        0x00200000
#define NYX_PMM_TOTAL_BYTES    (32 * 1024 * 1024)
#define NYX_VMM_PT_START       0x00100000
#define NYX_VMM_PT_END         0x00120000
#define NYX_KSTACK_START       0x00130000
/* Keep suffix-free for NYX_STR() in inline assembly */
#define NYX_KSTACK_TOP         0x00140000
#define NYX_HEAP_SIZE_BYTES    (6 * 1024 * 1024)

/* Hardware & kernel defaults (keep NYX_TIMER_HZ suffix-free for NYX_STR()) */
#define NYX_TIMER_HZ           100
#define NYX_SERIAL_BAUD        38400
#define NYX_FB_FALLBACK_COLS   80
#define NYX_FB_FALLBACK_ROWS   25

/* Feature flags (1 = enabled, 0 = disabled) */
#define NYX_ENABLE_ACPI        1
#define NYX_ENABLE_NET         1
#define NYX_ENABLE_FB          1
#define NYX_ENABLE_MOUSE       1

/* Stringify helper for inline assembly immediate operands */
#define NYX_STR_INNER(x)       #x
#define NYX_STR(x)             NYX_STR_INNER(x)

#endif /* NYXARA_CONFIG_H */
