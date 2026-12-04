use core::ptr;

use super::boot_info::{ColorField, FramebufferInfo};

const IDENTITY_MAP_END: u64 = 1u64 << 32;

#[derive(Clone, Copy)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

pub struct FramebufferWriter {
    base: *mut u8,
    info: FramebufferInfo,
}

impl FramebufferWriter {
    /// The framebuffer must be mapped writable at its physical address.
    pub unsafe fn new(info: FramebufferInfo) -> Option<Self> {
        let length = (info.pitch as u64).checked_mul(info.height as u64)?;
        let end = info.address.checked_add(length)?;
        if info.address >= IDENTITY_MAP_END || end > IDENTITY_MAP_END {
            return None;
        }

        Some(Self { base: info.address as *mut u8, info })
    }

    pub fn draw_status_panel(&mut self) {
        let background = Color { red: 12, green: 19, blue: 29 };
        let panel = Color { red: 29, green: 43, blue: 60 };
        let accent = Color { red: 93, green: 220, blue: 194 };
        let primary = Color { red: 238, green: 244, blue: 247 };
        let secondary = Color { red: 167, green: 190, blue: 199 };

        self.clear(background);
        let panel_width = self.info.width.saturating_sub(48).min(440);
        let panel_height = self.info.height.saturating_sub(48).min(180);
        self.fill_rect(24, 24, panel_width, panel_height, panel);
        self.fill_rect(24, 24, panel_width, 5, accent);
        self.draw_text(48, 48, 3, b"NEBULA OS", primary);
        self.draw_text(48, 96, 2, b"KERNEL ONLINE", accent);
        self.draw_text(48, 132, 2, b"FRAMEBUFFER READY", secondary);
    }

    fn clear(&mut self, color: Color) {
        self.fill_rect(0, 0, self.info.width, self.info.height, color);
    }

    fn fill_rect(&mut self, x: u32, y: u32, width: u32, height: u32, color: Color) {
        let right = x.saturating_add(width).min(self.info.width);
        let bottom = y.saturating_add(height).min(self.info.height);
        for pixel_y in y.min(bottom)..bottom {
            for pixel_x in x.min(right)..right {
                self.write_pixel(pixel_x, pixel_y, color);
            }
        }
    }

    fn draw_text(&mut self, mut x: u32, y: u32, scale: u32, text: &[u8], color: Color) {
        for &byte in text {
            let rows = glyph(byte);
            for (row_index, row_bits) in rows.iter().enumerate() {
                for column in 0..5 {
                    if row_bits & (1 << (4 - column)) != 0 {
                        self.fill_rect(
                            x.saturating_add(column * scale),
                            y.saturating_add(row_index as u32 * scale),
                            scale,
                            scale,
                            color,
                        );
                    }
                }
            }
            x = x.saturating_add(6 * scale);
        }
    }

    fn write_pixel(&mut self, x: u32, y: u32, color: Color) {
        if x >= self.info.width || y >= self.info.height {
            return;
        }

        let packed = (scale_channel(color.red, self.info.red) << self.info.red.shift)
            | (scale_channel(color.green, self.info.green) << self.info.green.shift)
            | (scale_channel(color.blue, self.info.blue) << self.info.blue.shift);
        let bytes_per_pixel = (self.info.bits_per_pixel / 8) as usize;
        let offset = y as usize * self.info.pitch as usize + x as usize * bytes_per_pixel;
        for byte_index in 0..bytes_per_pixel {
            unsafe {
                ptr::write_volatile(
                    self.base.add(offset + byte_index),
                    (packed >> (byte_index * 8)) as u8,
                );
            }
        }
    }
}

fn scale_channel(value: u8, field: ColorField) -> u32 {
    let maximum = (1u64 << field.width) - 1;
    ((value as u64 * maximum + 127) / 255) as u32
}

fn glyph(byte: u8) -> [u8; 7] {
    match byte {
        b'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        b'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        b'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        b'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        b'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        b'I' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x1F],
        b'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        b'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        b'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        b'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        b'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        b'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        b'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        b'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        b'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        _ => [0; 7],
    }
}
