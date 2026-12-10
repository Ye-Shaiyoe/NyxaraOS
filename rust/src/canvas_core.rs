use alloc::string::String;
use alloc::vec::Vec;

pub const MAX_HITBOX_WIDGETS: usize = 128;
pub const MAX_PPM_PIXELS: usize = 512 * 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WidgetAction {
    RunCommand(String),
    FillCommand(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanvasWidget {
    pub x: usize,
    pub y: isize,
    pub w: usize,
    pub h: usize,
    pub border_color: u32,
    pub hover_border: u32,
    pub left_action: WidgetAction,
    pub right_action: Option<WidgetAction>,
}

impl CanvasWidget {
    pub fn contains(&self, px: usize, py: usize) -> bool {
        if self.y < 0 || self.w == 0 || self.h == 0 {
            return false;
        }
        let wy = self.y as usize;
        px >= self.x
            && px < self.x.saturating_add(self.w)
            && py >= wy
            && py < wy.saturating_add(self.h)
    }
}

pub struct HitboxRegistry {
    widgets: Vec<CanvasWidget>,
    hovered: Option<usize>,
    max_widgets: usize,
}

impl HitboxRegistry {
    pub const fn new() -> Self {
        Self {
            widgets: Vec::new(),
            hovered: None,
            max_widgets: MAX_HITBOX_WIDGETS,
        }
    }

    pub fn len(&self) -> usize {
        self.widgets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.widgets.is_empty()
    }

    pub fn push(&mut self, widget: CanvasWidget) {
        if self.widgets.len() >= self.max_widgets {
            self.widgets.remove(0);
            if let Some(idx) = self.hovered {
                self.hovered = idx.checked_sub(1);
            }
        }
        self.widgets.push(widget);
    }

    pub fn scroll_up(&mut self, dy: usize) {
        let dy_signed = dy as isize;
        for w in &mut self.widgets {
            w.y -= dy_signed;
        }
        self.widgets.retain(|w| w.y + (w.h as isize) > 0);
        self.hovered = None;
    }

    pub fn clear(&mut self) {
        self.widgets.clear();
        self.hovered = None;
    }

    pub fn hit_test(&self, px: usize, py: usize) -> Option<usize> {
        for (idx, widget) in self.widgets.iter().enumerate().rev() {
            if widget.contains(px, py) {
                return Some(idx);
            }
        }
        None
    }

    /// Update hovered widget and return `(unhovered, hovered)` only when selection changes.
    pub fn update_hover(
        &mut self,
        px: usize,
        py: usize,
    ) -> (Option<CanvasWidget>, Option<CanvasWidget>) {
        let next = self.hit_test(px, py);
        if next == self.hovered {
            return (None, None);
        }
        let prev_widget = self.hovered.and_then(|idx| self.widgets.get(idx).cloned());
        let next_widget = next.and_then(|idx| self.widgets.get(idx).cloned());
        self.hovered = next;
        (prev_widget, next_widget)
    }

    pub fn action_at(&self, px: usize, py: usize, right_click: bool) -> Option<WidgetAction> {
        let idx = self.hit_test(px, py)?;
        let widget = self.widgets.get(idx)?;
        if right_click {
            if let Some(ref right) = widget.right_action {
                return Some(right.clone());
            }
        }
        Some(widget.left_action.clone())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteClass {
    Null,
    Whitespace,
    Printable,
    Control,
}

pub fn classify_byte(b: u8) -> ByteClass {
    match b {
        0x00 => ByteClass::Null,
        b' ' | b'\t' | b'\n' | b'\r' => ByteClass::Whitespace,
        0x21..=0x7E => ByteClass::Printable,
        _ => ByteClass::Control,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartEntry {
    pub label: String,
    pub value: u32,
}

pub fn parse_chart_args(args: &[String]) -> Vec<ChartEntry> {
    let mut entries = Vec::new();
    for token in args {
        let split = token.split_once(':').or_else(|| token.split_once('='));
        let Some((label, raw_val)) = split else {
            continue;
        };
        let label = label.trim();
        if label.is_empty() {
            continue;
        }
        if let Ok(value) = raw_val.trim().parse::<u32>() {
            entries.push(ChartEntry {
                label: String::from(label),
                value,
            });
        }
    }
    entries
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PpmImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}

fn next_ppm_token(data: &[u8], pos: &mut usize) -> Option<String> {
    while *pos < data.len() {
        let b = data[*pos];
        if b == b'#' {
            while *pos < data.len() && data[*pos] != b'\n' {
                *pos += 1;
            }
        } else if b.is_ascii_whitespace() {
            *pos += 1;
        } else {
            break;
        }
    }
    if *pos >= data.len() {
        return None;
    }
    let start = *pos;
    while *pos < data.len() && !data[*pos].is_ascii_whitespace() && data[*pos] != b'#' {
        *pos += 1;
    }
    core::str::from_utf8(&data[start..*pos])
        .ok()
        .map(String::from)
}

pub fn parse_ppm(data: &[u8]) -> Result<PpmImage, &'static str> {
    let mut pos = 0;
    let magic = next_ppm_token(data, &mut pos).ok_or("Missing PPM magic header")?;
    let is_binary = match magic.as_str() {
        "P6" => true,
        "P3" => false,
        _ => return Err("Unsupported image format (expected P3 or P6 PPM)"),
    };

    let w_tok = next_ppm_token(data, &mut pos).ok_or("Missing PPM width")?;
    let h_tok = next_ppm_token(data, &mut pos).ok_or("Missing PPM height")?;
    let max_tok = next_ppm_token(data, &mut pos).ok_or("Missing PPM maxval")?;

    let width: usize = w_tok.parse().map_err(|_| "Invalid PPM width")?;
    let height: usize = h_tok.parse().map_err(|_| "Invalid PPM height")?;
    let maxval: usize = max_tok.parse().map_err(|_| "Invalid PPM maxval")?;

    if width == 0 || height == 0 || maxval == 0 || maxval > 255 {
        return Err("Invalid PPM dimensions or color depth");
    }
    let count = width.checked_mul(height).ok_or("PPM dimensions overflow")?;
    if count > MAX_PPM_PIXELS {
        return Err("PPM image too large for kernel canvas");
    }

    let mut pixels = Vec::with_capacity(count);
    if is_binary {
        if pos >= data.len() || !data[pos].is_ascii_whitespace() {
            return Err("Malformed P6 PPM header terminator");
        }
        pos += 1;
        let needed = count.checked_mul(3).ok_or("PPM byte size overflow")?;
        if data.len().saturating_sub(pos) < needed {
            return Err("Truncated P6 PPM pixel payload");
        }
        for i in 0..count {
            let base = pos + i * 3;
            let r = (data[base] as usize * 255 / maxval) as u32;
            let g = (data[base + 1] as usize * 255 / maxval) as u32;
            let b = (data[base + 2] as usize * 255 / maxval) as u32;
            pixels.push((r << 16) | (g << 8) | b);
        }
    } else {
        for _ in 0..count {
            let r_s = next_ppm_token(data, &mut pos).ok_or("Truncated P3 PPM pixel data")?;
            let g_s = next_ppm_token(data, &mut pos).ok_or("Truncated P3 PPM pixel data")?;
            let b_s = next_ppm_token(data, &mut pos).ok_or("Truncated P3 PPM pixel data")?;
            let r_v: usize = r_s.parse().map_err(|_| "Invalid P3 channel value")?;
            let g_v: usize = g_s.parse().map_err(|_| "Invalid P3 channel value")?;
            let b_v: usize = b_s.parse().map_err(|_| "Invalid P3 channel value")?;
            if r_v > maxval || g_v > maxval || b_v > maxval {
                return Err("P3 pixel value exceeds maxval");
            }
            let r = (r_v * 255 / maxval) as u32;
            let g = (g_v * 255 / maxval) as u32;
            let b = (b_v * 255 / maxval) as u32;
            pixels.push((r << 16) | (g << 8) | b);
        }
    }

    Ok(PpmImage {
        width,
        height,
        pixels,
    })
}
