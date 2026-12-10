use crate::canvas_core::{
    classify_byte, parse_chart_args, parse_ppm, ByteClass, CanvasWidget, ChartEntry,
    HitboxRegistry, PpmImage, WidgetAction,
};
use crate::font::{FONT_H, FONT_W};
use crate::framebuffer::{self, palette};
use crate::vga::{self, Color};
use crate::{print_colored, println};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::UnsafeCell;

struct CanvasState {
    rich_enabled: bool,
    registry: HitboxRegistry,
}

struct SafeCanvasState(UnsafeCell<CanvasState>);
unsafe impl Sync for SafeCanvasState {}

static CANVAS_STATE: SafeCanvasState = SafeCanvasState(UnsafeCell::new(CanvasState {
    rich_enabled: true,
    registry: HitboxRegistry::new(),
}));

fn with_canvas<F, R>(f: F) -> R
where
    F: FnOnce(&mut CanvasState) -> R,
{
    unsafe { f(&mut *CANVAS_STATE.0.get()) }
}

pub fn is_rich_enabled() -> bool {
    framebuffer::is_active() && !vga::is_capturing() && with_canvas(|s| s.rich_enabled)
}

pub fn set_rich_enabled(enabled: bool) {
    with_canvas(|s| s.rich_enabled = enabled);
}

pub fn hitbox_count() -> usize {
    with_canvas(|s| s.registry.len())
}

pub fn on_scroll_up(dy: usize) {
    with_canvas(|s| s.registry.scroll_up(dy));
}

pub fn on_clear() {
    with_canvas(|s| s.registry.clear());
}

pub fn update_hover(mx: usize, my: usize) {
    if !framebuffer::is_active() {
        return;
    }
    let (prev, next) = with_canvas(|s| s.registry.update_hover(mx, my));
    if let Some(w) = prev {
        draw_widget_border(&w, false);
    }
    if let Some(w) = next {
        draw_widget_border(&w, true);
    }
}

pub fn click_at(mx: usize, my: usize, right_click: bool) -> Option<WidgetAction> {
    if !framebuffer::is_active() {
        return None;
    }
    with_canvas(|s| s.registry.action_at(mx, my, right_click))
}

fn draw_widget_border(w: &CanvasWidget, hovered: bool) {
    if w.y < 0 || w.w < 4 || w.h < 4 {
        return;
    }
    let y = w.y as usize;
    let border = if hovered {
        w.hover_border
    } else {
        w.border_color
    };
    framebuffer::fill_rect(w.x + 1, y, w.w - 2, 1, border);
    framebuffer::fill_rect(w.x + 1, y + w.h - 1, w.w - 2, 1, border);
    framebuffer::fill_rect(w.x, y + 1, 1, w.h - 2, border);
    framebuffer::fill_rect(w.x + w.w - 1, y + 1, 1, w.h - 2, border);
}

/// Reserve `rows` full terminal rows starting at column 0, scrolling if needed.
/// Returns `(start_row, reserved_rows)`.
pub fn reserve_rows(rows: usize) -> Option<(usize, usize)> {
    if !framebuffer::is_active() {
        return None;
    }
    let total_rows = framebuffer::rows();
    if total_rows < 2 {
        return None;
    }
    if framebuffer::get_cursor().0 > 0 {
        framebuffer::putchar(b'\n');
    }
    let count = rows.clamp(1, total_rows - 1);
    for _ in 0..count {
        framebuffer::putchar(b'\n');
    }
    let (_, cur_y) = framebuffer::get_cursor();
    let start_row = cur_y.saturating_sub(count);
    Some((start_row, count))
}

#[derive(Clone)]
pub struct ChipSpec {
    pub badge: String,
    pub badge_bg: u32,
    pub badge_fg: u32,
    pub label: String,
    pub meta: Option<String>,
    pub bg: u32,
    pub border: u32,
    pub hover_border: u32,
    pub text_fg: u32,
    pub left_action: WidgetAction,
    pub right_action: Option<WidgetAction>,
}

/// Draw a responsive wrapping flow of clickable rounded chips inline in the terminal.
pub fn emit_chips(chips: &[ChipSpec]) {
    if !framebuffer::is_active() || chips.is_empty() {
        return;
    }

    let fb_w = framebuffer::width();
    let margin_x = 16usize;
    let gap_x = 10usize;
    let chip_h = 22usize;
    let pad_x = 8usize;

    let mut cur_x = margin_x;
    let mut row_py: Option<usize> = None;

    for chip in chips {
        let badge_chars = if chip.badge.is_empty() {
            0
        } else {
            chip.badge.len() + 1
        };
        let meta_chars = chip.meta.as_ref().map_or(0, |m| m.len() + 2);
        let text_chars = badge_chars + chip.label.len() + meta_chars;
        let chip_w = (pad_x * 2 + text_chars * FONT_W).min(fb_w.saturating_sub(margin_x * 2));

        if row_py.is_none() || cur_x + chip_w > fb_w.saturating_sub(margin_x) {
            let Some((start_row, _)) = reserve_rows(2) else {
                return;
            };
            row_py = Some(start_row * FONT_H + 5);
            cur_x = margin_x;
        }

        let py = row_py.unwrap();
        framebuffer::draw_rounded_chip(cur_x, py, chip_w, chip_h, chip.bg, chip.border);

        let text_y = py + 3;
        let mut draw_x = cur_x + pad_x;

        if !chip.badge.is_empty() {
            let bw = chip.badge.len() * FONT_W + 6;
            framebuffer::fill_rect(draw_x - 3, py + 2, bw, chip_h - 4, chip.badge_bg);
            framebuffer::draw_text_transparent(&chip.badge, draw_x, text_y, chip.badge_fg);
            draw_x += badge_chars * FONT_W;
        }

        let max_label_chars = (cur_x + chip_w - pad_x).saturating_sub(draw_x) / FONT_W;
        let label_slice = if chip.label.len() > max_label_chars {
            &chip.label[..max_label_chars]
        } else {
            chip.label.as_str()
        };
        framebuffer::draw_text_transparent(label_slice, draw_x, text_y, chip.text_fg);
        draw_x += label_slice.len() * FONT_W;

        if let Some(ref meta) = chip.meta {
            let avail = (cur_x + chip_w - pad_x).saturating_sub(draw_x) / FONT_W;
            if avail >= meta.len() + 2 {
                draw_x += 2 * FONT_W;
                framebuffer::draw_text_transparent(meta, draw_x, text_y, palette::OVERLAY);
            }
        }

        with_canvas(|s| {
            s.registry.push(CanvasWidget {
                x: cur_x,
                y: py as isize,
                w: chip_w,
                h: chip_h,
                border_color: chip.border,
                hover_border: chip.hover_border,
                left_action: chip.left_action.clone(),
                right_action: chip.right_action.clone(),
            });
        });

        cur_x += chip_w + gap_x;
    }
}

/// Draw an inline horizontal usage gauge bar with optional peak marker.
pub fn draw_gauge_bar(
    label: &str,
    readout: &str,
    used: usize,
    total: usize,
    peak: Option<usize>,
    fill_color: u32,
) {
    let Some((start_row, _)) = reserve_rows(2) else {
        return;
    };
    let fb_w = framebuffer::width();
    let x = 16usize;
    let bar_w = fb_w.saturating_sub(32).min(580);
    let top_y = start_row * FONT_H;
    let bar_y = top_y + FONT_H + 2;
    let bar_h = 11usize;

    framebuffer::draw_text_transparent(label, x, top_y, palette::TEXT);
    let readout_w = readout.len() * FONT_W;
    if bar_w > readout_w + 16 {
        framebuffer::draw_text_transparent(readout, x + bar_w - readout_w, top_y, palette::SUBTEXT);
    }

    framebuffer::draw_rounded_chip(x, bar_y, bar_w, bar_h, palette::SURFACE0, palette::SURFACE1);
    let inner_w = bar_w.saturating_sub(4);
    let fill_w = if total > 0 {
        (used.min(total) * inner_w) / total
    } else {
        0
    };
    if fill_w > 0 {
        framebuffer::fill_rect(x + 2, bar_y + 2, fill_w, bar_h - 4, fill_color);
    }

    if let Some(p) = peak {
        if total > 0 && p > 0 {
            let px_off = ((p.min(total) * inner_w) / total).min(inner_w.saturating_sub(2));
            framebuffer::fill_rect(x + 2 + px_off, bar_y + 1, 2, bar_h - 2, palette::YELLOW);
        }
    }
}

/// Draw an inline multi-bar vertical TrueColor chart inside the terminal stream.
pub fn draw_bar_chart(title: &str, entries: &[ChartEntry]) {
    if !framebuffer::is_active() || entries.is_empty() {
        return;
    }
    let Some((start_row, _)) = reserve_rows(9) else {
        return;
    };

    let fb_w = framebuffer::width();
    let card_x = 16usize;
    let card_y = start_row * FONT_H + 4;
    let card_w = fb_w.saturating_sub(32).min(660);
    let card_h = 9 * FONT_H - 8;

    framebuffer::draw_rounded_chip(
        card_x,
        card_y,
        card_w,
        card_h,
        palette::SURFACE0,
        palette::SURFACE1,
    );
    framebuffer::draw_text_transparent(title, card_x + 12, card_y + 6, palette::LAVENDER);

    let plot_x = card_x + 16;
    let plot_y = card_y + 28;
    let plot_w = card_w.saturating_sub(32);
    let plot_h = card_h.saturating_sub(54);
    let baseline_y = plot_y + plot_h;

    framebuffer::fill_rect(plot_x, baseline_y, plot_w, 1, palette::OVERLAY);

    let max_val = entries.iter().map(|e| e.value).max().unwrap_or(1).max(1);
    let colors = [
        palette::BLUE,
        palette::GREEN,
        palette::MAUVE,
        palette::PEACH,
        palette::SKY,
        palette::PINK,
        palette::TEAL,
        palette::YELLOW,
    ];

    let count = entries.len().min(10);
    let slot_w = (plot_w / count).max(24);
    let bar_w = (slot_w * 3 / 5).clamp(12, 48);

    for (i, entry) in entries.iter().take(count).enumerate() {
        let bx = plot_x + i * slot_w + (slot_w.saturating_sub(bar_w)) / 2;
        let bh = ((entry.value as usize) * plot_h.saturating_sub(16)) / (max_val as usize);
        let bh = bh.max(if entry.value > 0 { 4 } else { 0 });
        let by = baseline_y.saturating_sub(bh);
        let color = colors[i % colors.len()];

        if bh > 0 {
            framebuffer::fill_rect(bx, by, bar_w, bh, color);
        }

        let val_str = format!("{}", entry.value);
        let vx = bx + bar_w / 2;
        let v_off = vx.saturating_sub((val_str.len() * FONT_W) / 2);
        if by >= card_y + 20 {
            framebuffer::draw_text_transparent(
                &val_str,
                v_off,
                by.saturating_sub(15),
                palette::TEXT,
            );
        }

        let max_lbl = (slot_w / FONT_W).saturating_sub(1).max(1);
        let lbl = if entry.label.len() > max_lbl {
            &entry.label[..max_lbl]
        } else {
            entry.label.as_str()
        };
        let lx = vx.saturating_sub((lbl.len() * FONT_W) / 2);
        framebuffer::draw_text_transparent(lbl, lx, baseline_y + 3, palette::SUBTEXT);
    }
}

/// Draw an inline pixel waveform/sparkline card inside the terminal stream.
pub fn draw_sparkline_card(title: &str, samples: &[u32], line_color: u32) {
    if !framebuffer::is_active() || samples.len() < 2 {
        return;
    }
    let Some((start_row, _)) = reserve_rows(7) else {
        return;
    };

    let fb_w = framebuffer::width();
    let card_x = 16usize;
    let card_y = start_row * FONT_H + 4;
    let card_w = fb_w.saturating_sub(32).min(660);
    let card_h = 7 * FONT_H - 8;

    framebuffer::draw_rounded_chip(
        card_x,
        card_y,
        card_w,
        card_h,
        palette::SURFACE0,
        palette::SURFACE1,
    );
    framebuffer::draw_text_transparent(title, card_x + 12, card_y + 6, palette::SKY);

    let plot_x = card_x + 16;
    let plot_y = card_y + 26;
    let plot_w = card_w.saturating_sub(32);
    let plot_h = card_h.saturating_sub(36);

    for step in 0..=2 {
        let gy = plot_y + (plot_h * step) / 2;
        for gx in (plot_x..plot_x + plot_w).step_by(6) {
            framebuffer::fill_rect(gx, gy, 2, 1, palette::SURFACE1);
        }
    }

    let max_v = samples.iter().copied().max().unwrap_or(1).max(1);
    let min_v = samples.iter().copied().min().unwrap_or(0);
    let span = (max_v - min_v).max(1);
    let n = samples.len();

    let mut prev_pt: Option<(isize, isize)> = None;
    for (i, &val) in samples.iter().enumerate() {
        let px = plot_x + (i * plot_w) / (n - 1);
        let norm = ((val - min_v) as usize) * plot_h;
        let py = (plot_y + plot_h).saturating_sub(norm / (span as usize));
        let pt = (px as isize, py as isize);
        if let Some((x0, y0)) = prev_pt {
            framebuffer::draw_line(x0, y0, pt.0, pt.1, line_color);
            framebuffer::draw_line(x0, y0 + 1, pt.0, pt.1 + 1, line_color);
        }
        prev_pt = Some(pt);
    }
}

/// Render an inline color-coded hex + ASCII inspector with interactive paging chips.
pub fn render_hex_view(path: &str, data: &[u8], offset: usize) {
    const BYTES_PER_ROW: usize = 16;
    const MAX_ROWS: usize = 12;
    const PAGE_SIZE: usize = BYTES_PER_ROW * MAX_ROWS;

    let start = offset.min(data.len());
    let end = (start + PAGE_SIZE).min(data.len());
    let slice = &data[start..end];
    let num_rows = (slice.len() + BYTES_PER_ROW - 1) / BYTES_PER_ROW;

    if !is_rich_enabled() {
        println!("Hex: {} ({} bytes) @ 0x{:04X}", path, data.len(), start);
        for row_idx in 0..num_rows {
            let row_off = start + row_idx * BYTES_PER_ROW;
            let row_end = (row_off + BYTES_PER_ROW).min(end);
            crate::print!("{:08X}: ", row_off);
            for b in &data[row_off..row_end] {
                crate::print!("{:02X} ", b);
            }
            println!();
        }
        return;
    }

    let total_card_rows = (num_rows + 2).max(3);
    let Some((start_row, _)) = reserve_rows(total_card_rows) else {
        return;
    };

    let card_x = 16usize;
    let card_y = start_row * FONT_H + 2;
    let card_w = framebuffer::width().saturating_sub(32).min(670);
    let card_h = total_card_rows * FONT_H - 4;

    framebuffer::draw_rounded_chip(
        card_x,
        card_y,
        card_w,
        card_h,
        palette::SURFACE0,
        palette::SURFACE1,
    );
    let header = format!(
        "HEX {} | 0x{:04X}..0x{:04X} / {} bytes",
        path,
        start,
        end,
        data.len()
    );
    framebuffer::draw_text_transparent(&header, card_x + 12, card_y + 4, palette::LAVENDER);

    for row_idx in 0..num_rows {
        let row_off = start + row_idx * BYTES_PER_ROW;
        let row_end = (row_off + BYTES_PER_ROW).min(end);
        let py = card_y + 22 + row_idx * FONT_H;

        let off_str = format!("{:06X}:", row_off);
        framebuffer::draw_text_transparent(&off_str, card_x + 12, py, palette::MAUVE);

        let mut hx = card_x + 12 + 8 * FONT_W;
        let mut ax = hx + 16 * 3 * FONT_W + 8;

        for b in &data[row_off..row_end] {
            let color = match classify_byte(*b) {
                ByteClass::Null => palette::OVERLAY,
                ByteClass::Printable => palette::GREEN,
                ByteClass::Whitespace => palette::SKY,
                ByteClass::Control => palette::PEACH,
            };
            let hex_s = format!("{:02X}", b);
            framebuffer::draw_text_transparent(&hex_s, hx, py, color);
            hx += 3 * FONT_W;

            let ascii_ch = if *b >= 0x20 && *b <= 0x7E {
                *b as char
            } else {
                '.'
            };
            let mut ch_buf = [0u8; 4];
            let ch_s = ascii_ch.encode_utf8(&mut ch_buf);
            framebuffer::draw_text_transparent(ch_s, ax, py, color);
            ax += FONT_W;
        }
    }

    let mut nav_chips = Vec::new();
    if start > 0 {
        let prev = start.saturating_sub(PAGE_SIZE);
        nav_chips.push(ChipSpec {
            badge: String::from("NAV"),
            badge_bg: palette::BLUE,
            badge_fg: palette::BASE,
            label: format!("Prev ({}B)", PAGE_SIZE),
            meta: None,
            bg: palette::SURFACE0,
            border: palette::SURFACE1,
            hover_border: palette::SAPPHIRE,
            text_fg: palette::TEXT,
            left_action: WidgetAction::RunCommand(format!("hex {} {}", path, prev)),
            right_action: None,
        });
    }
    if end < data.len() {
        nav_chips.push(ChipSpec {
            badge: String::from("NAV"),
            badge_bg: palette::BLUE,
            badge_fg: palette::BASE,
            label: format!("Next ({}B)", PAGE_SIZE),
            meta: None,
            bg: palette::SURFACE0,
            border: palette::SURFACE1,
            hover_border: palette::SAPPHIRE,
            text_fg: palette::TEXT,
            left_action: WidgetAction::RunCommand(format!("hex {} {}", path, end)),
            right_action: None,
        });
    }
    nav_chips.push(ChipSpec {
        badge: String::from("EDIT"),
        badge_bg: palette::GREEN,
        badge_fg: palette::BASE,
        label: String::from("Open in mway"),
        meta: None,
        bg: palette::SURFACE0,
        border: palette::SURFACE1,
        hover_border: palette::GREEN,
        text_fg: palette::TEXT,
        left_action: WidgetAction::RunCommand(format!("mway {}", path)),
        right_action: None,
    });
    emit_chips(&nav_chips);
}

/// Blit an inline PPM or procedural RGB image directly into the terminal stream.
pub fn draw_inline_image(title: &str, img: &PpmImage) {
    if !framebuffer::is_active() || img.width == 0 || img.height == 0 {
        return;
    }
    let max_w = framebuffer::width().saturating_sub(64).min(360);
    let max_h = ((framebuffer::rows().saturating_sub(6)) * FONT_H)
        .min(220)
        .max(32);

    let scale_w = img.width.min(max_w);
    let scale_h = ((img.height * scale_w) / img.width).clamp(1, max_h);
    let draw_w = ((img.width * scale_h) / img.height).clamp(1, max_w);
    let draw_h = scale_h;

    let rows_needed = (draw_h + 30 + FONT_H - 1) / FONT_H;
    let Some((start_row, _)) = reserve_rows(rows_needed) else {
        return;
    };

    let card_x = 16usize;
    let card_y = start_row * FONT_H + 2;
    let card_w = (draw_w + 24).max(title.len() * FONT_W + 24);
    let card_h = rows_needed * FONT_H - 4;

    framebuffer::draw_rounded_chip(
        card_x,
        card_y,
        card_w,
        card_h,
        palette::SURFACE0,
        palette::SURFACE1,
    );
    framebuffer::draw_text_transparent(title, card_x + 12, card_y + 4, palette::TEAL);

    let img_x = card_x + 12;
    let img_y = card_y + 22;
    for dy in 0..draw_h {
        let sy = (dy * img.height) / draw_h;
        for dx in 0..draw_w {
            let sx = (dx * img.width) / draw_w;
            let color = img.pixels[sy * img.width + sx];
            framebuffer::put_pixel(img_x + dx, img_y + dy, color);
        }
    }
}

fn generate_galaxy_emblem() -> PpmImage {
    let w = 64usize;
    let h = 64usize;
    let mut pixels = Vec::with_capacity(w * h);
    let cx = 32isize;
    let cy = 32isize;

    for y in 0..h {
        for x in 0..w {
            let dx = x as isize - cx;
            let dy = y as isize - cy;
            let dist2 = dx * dx + dy * dy;

            let color = if dist2 < 49 {
                palette::YELLOW
            } else if dist2 < 196 {
                if (dx + dy) & 4 == 0 {
                    palette::MAUVE
                } else {
                    palette::LAVENDER
                }
            } else if dist2 < 529 {
                let ring = (dx * dx + (dy * 2) * (dy * 2)) / 2;
                if ring < 420 && ring > 180 {
                    palette::SKY
                } else {
                    0x11111B
                }
            } else if ((x * 17 + y * 31) % 97) == 0 {
                palette::TEXT
            } else {
                0x0B0B14
            };
            pixels.push(color);
        }
    }
    PpmImage {
        width: w,
        height: h,
        pixels,
    }
}

pub fn render_demo() {
    if !framebuffer::is_active() {
        print_colored!(Color::LightRed, Color::Black, "Error: ");
        println!("Unified Rich-Canvas requires active VBE linear framebuffer mode.");
        return;
    }

    if let Some((start_row, _)) = reserve_rows(2) {
        framebuffer::draw_banner_bg(start_row, 0x1E1E2E, 0x313244);
        framebuffer::draw_text_transparent(
            " Nyxara Unified Rich-Canvas Terminal  |  Inline Widgets + Live Mouse",
            16,
            start_row * FONT_H,
            palette::LAVENDER,
        );
        framebuffer::draw_text_transparent(
            " Click any chip below to run actions, or click on the prompt line to move cursor.",
            16,
            (start_row + 1) * FONT_H,
            palette::SUBTEXT,
        );
    }

    let pmm_total = crate::pmm::total_memory() / 1024;
    let pmm_used = crate::pmm::used_memory() / 1024;
    draw_gauge_bar(
        "Physical Memory (PMM)",
        &format!("{} KB / {} KB", pmm_used, pmm_total),
        pmm_used,
        pmm_total,
        None,
        palette::SKY,
    );
    draw_gauge_bar(
        "Kernel Heap (Peak Marker)",
        &format!(
            "{} KB / {} KB",
            crate::heap::heap_used() / 1024,
            crate::heap::heap_capacity() / 1024
        ),
        crate::heap::heap_used(),
        crate::heap::heap_capacity(),
        Some(crate::heap::heap_peak()),
        palette::GREEN,
    );

    let chart_entries = [
        ChartEntry {
            label: String::from("PMM%"),
            value: ((pmm_used * 100) / pmm_total.max(1)) as u32,
        },
        ChartEntry {
            label: String::from("Heap%"),
            value: ((crate::heap::heap_used() * 100) / crate::heap::heap_capacity().max(1)) as u32,
        },
        ChartEntry {
            label: String::from("Pages"),
            value: crate::vmm::total_mapped_pages().min(9999) as u32,
        },
        ChartEntry {
            label: String::from("Hits"),
            value: hitbox_count() as u32,
        },
        ChartEntry {
            label: String::from("Files"),
            value: crate::vfs::list_files().len() as u32,
        },
    ];
    draw_bar_chart("Live Kernel Subsystem Telemetry", &chart_entries);

    let wave_samples = [
        18, 34, 52, 68, 76, 72, 58, 40, 26, 22, 32, 48, 66, 82, 86, 74, 54, 36, 24, 30,
    ];
    draw_sparkline_card(
        "Inline Canvas Waveform Stream",
        &wave_samples,
        palette::TEAL,
    );

    let emblem = generate_galaxy_emblem();
    draw_inline_image("Inline Pixel Buffer (64x64 Nyxara Emblem)", &emblem);

    let action_chips = [
        ChipSpec {
            badge: String::from("FS"),
            badge_bg: palette::MAUVE,
            badge_fg: palette::BASE,
            label: String::from("Browse /"),
            meta: None,
            bg: palette::SURFACE0,
            border: palette::MAUVE,
            hover_border: palette::YELLOW,
            text_fg: palette::TEXT,
            left_action: WidgetAction::RunCommand(String::from("ls /")),
            right_action: None,
        },
        ChipSpec {
            badge: String::from("SYS"),
            badge_bg: palette::SKY,
            badge_fg: palette::BASE,
            label: String::from("lalaufetch"),
            meta: None,
            bg: palette::SURFACE0,
            border: palette::SKY,
            hover_border: palette::YELLOW,
            text_fg: palette::TEXT,
            left_action: WidgetAction::RunCommand(String::from("lalaufetch")),
            right_action: None,
        },
        ChipSpec {
            badge: String::from("VMM"),
            badge_bg: palette::GREEN,
            badge_fg: palette::BASE,
            label: String::from("Run VMM Test"),
            meta: None,
            bg: palette::SURFACE0,
            border: palette::GREEN,
            hover_border: palette::YELLOW,
            text_fg: palette::TEXT,
            left_action: WidgetAction::RunCommand(String::from("vmm test")),
            right_action: None,
        },
        ChipSpec {
            badge: String::from("ART"),
            badge_bg: palette::PEACH,
            badge_fg: palette::BASE,
            label: String::from("Open Paint"),
            meta: None,
            bg: palette::SURFACE0,
            border: palette::PEACH,
            hover_border: palette::YELLOW,
            text_fg: palette::TEXT,
            left_action: WidgetAction::RunCommand(String::from("paint")),
            right_action: None,
        },
    ];
    emit_chips(&action_chips);
}

fn render_palette_chips() {
    let mut chips = Vec::new();
    for idx in 0..16u8 {
        let color = Color::from_u8(idx).to_rgb();
        chips.push(ChipSpec {
            badge: format!("{:02}", idx),
            badge_bg: color,
            badge_fg: if idx == 0 || idx == 1 || idx == 8 {
                palette::TEXT
            } else {
                palette::BASE
            },
            label: format!("C{}", idx),
            meta: None,
            bg: palette::SURFACE0,
            border: color,
            hover_border: palette::TEXT,
            text_fg: palette::TEXT,
            left_action: WidgetAction::RunCommand(format!("color {} 0", idx)),
            right_action: None,
        });
    }
    emit_chips(&chips);
}

pub fn cmd_hex(args: &[String]) -> i32 {
    let Some(path) = args.first() else {
        print_colored!(Color::LightRed, Color::Black, "Usage: ");
        println!("hex <file> [offset]");
        return 1;
    };
    let offset = args
        .get(1)
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0);
    let Some(data) = crate::vfs::read_file(path) else {
        print_colored!(Color::LightRed, Color::Black, "Error: ");
        println!("File '{}' not found", path);
        return 1;
    };
    render_hex_view(path, &data, offset);
    0
}

pub fn cmd_canvas(args: &[String]) -> i32 {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("status");
    match sub {
        "on" => {
            set_rich_enabled(true);
            print_colored!(Color::LightGreen, Color::Black, "[CANVAS] ");
            println!("Unified Rich-Canvas mode enabled.");
            0
        }
        "off" => {
            set_rich_enabled(false);
            print_colored!(Color::Yellow, Color::Black, "[CANVAS] ");
            println!("Unified Rich-Canvas mode disabled (plain text mode).");
            0
        }
        "clear" => {
            on_clear();
            println!("Cleared active canvas widget hitboxes.");
            0
        }
        "demo" => {
            render_demo();
            0
        }
        "palette" => {
            if !is_rich_enabled() {
                println!("Canvas palette requires active framebuffer & rich mode.");
                return 1;
            }
            println!("Click a swatch chip to set shell foreground color:");
            render_palette_chips();
            0
        }
        "chart" => {
            let entries = parse_chart_args(&args[1..]);
            if entries.is_empty() {
                print_colored!(Color::LightRed, Color::Black, "Usage: ");
                println!("canvas chart <label:val> ... (e.g. canvas chart Boot:12 Heap:45 Net:64)");
                return 1;
            }
            if is_rich_enabled() {
                draw_bar_chart("Canvas Inline Bar Chart", &entries);
            } else {
                for e in entries {
                    println!("  {:<12}: {}", e.label, e.value);
                }
            }
            0
        }
        "hex" => cmd_hex(&args[1..]),
        "img" => {
            let Some(path) = args.get(1) else {
                print_colored!(Color::LightRed, Color::Black, "Usage: ");
                println!("canvas img <file.ppm>");
                return 1;
            };
            if !is_rich_enabled() {
                println!("Inline image viewer requires active framebuffer mode.");
                return 1;
            }
            let Some(data) = crate::vfs::read_file(path) else {
                print_colored!(Color::LightRed, Color::Black, "Error: ");
                println!("File '{}' not found", path);
                return 1;
            };
            match parse_ppm(&data) {
                Ok(img) => {
                    let caption = format!("{} ({}x{} PPM)", path, img.width, img.height);
                    draw_inline_image(&caption, &img);
                    0
                }
                Err(e) => {
                    print_colored!(Color::LightRed, Color::Black, "Error: ");
                    println!("{}", e);
                    1
                }
            }
        }
        "status" => {
            print_colored!(
                Color::LightCyan,
                Color::Black,
                "Unified Rich-Canvas Terminal:\n"
            );
            if framebuffer::is_active() {
                println!(
                    "  Display      : {}x{} @ 32bpp ({}x{} grid)",
                    framebuffer::width(),
                    framebuffer::height(),
                    framebuffer::cols(),
                    framebuffer::rows()
                );
            } else {
                println!("  Display      : VGA text fallback (80x25)");
            }
            println!(
                "  Rich Widgets : {}",
                if with_canvas(|s| s.rich_enabled) {
                    "ENABLED"
                } else {
                    "DISABLED"
                }
            );
            println!("  Live Hitboxes: {}", hitbox_count());
            if is_rich_enabled() {
                let chips = [
                    ChipSpec {
                        badge: String::from("DEMO"),
                        badge_bg: palette::MAUVE,
                        badge_fg: palette::BASE,
                        label: String::from("Launch Showcase"),
                        meta: None,
                        bg: palette::SURFACE0,
                        border: palette::MAUVE,
                        hover_border: palette::YELLOW,
                        text_fg: palette::TEXT,
                        left_action: WidgetAction::RunCommand(String::from("canvas demo")),
                        right_action: None,
                    },
                    ChipSpec {
                        badge: String::from("CLR"),
                        badge_bg: palette::SKY,
                        badge_fg: palette::BASE,
                        label: String::from("Color Swatches"),
                        meta: None,
                        bg: palette::SURFACE0,
                        border: palette::SKY,
                        hover_border: palette::YELLOW,
                        text_fg: palette::TEXT,
                        left_action: WidgetAction::RunCommand(String::from("canvas palette")),
                        right_action: None,
                    },
                ];
                emit_chips(&chips);
            }
            0
        }
        _ => {
            print_colored!(Color::LightRed, Color::Black, "Usage: ");
            println!(
                "canvas [status|demo|on|off|palette|chart <k:v...>|hex <file>|img <ppm>|clear]"
            );
            1
        }
    }
}
