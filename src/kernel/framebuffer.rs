// NebulaOS - A hobby operating system
// Copyright (C) 2026 NebulaJapanese-1221 <nebulajapanese@gmail.com>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

use core::ptr;

use super::boot_info::{ColorField, FramebufferInfo};

const IDENTITY_MAP_END: u64 = 1u64 << 32;
const BACKBUFFER_WIDTH: usize = 800;
const BACKBUFFER_HEIGHT: usize = 600;

static mut BACKBUFFER: [u32; BACKBUFFER_WIDTH * BACKBUFFER_HEIGHT] =
    [0; BACKBUFFER_WIDTH * BACKBUFFER_HEIGHT];

#[derive(Clone, Copy)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Color {
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }
}

pub struct FramebufferWriter {
    front: *mut u8,
    back: *mut u32,
    info: FramebufferInfo,
}

impl FramebufferWriter {
    /// The framebuffer must be mapped writable at its physical address.
    pub unsafe fn new(info: FramebufferInfo) -> Option<Self> {
        let length = (info.pitch as u64).checked_mul(info.height as u64)?;
        let end = info.address.checked_add(length)?;
        if info.address >= IDENTITY_MAP_END
            || end > IDENTITY_MAP_END
            || info.width as usize > BACKBUFFER_WIDTH
            || info.height as usize > BACKBUFFER_HEIGHT
        {
            return None;
        }

        Some(Self {
            front: info.address as *mut u8,
            back: ptr::addr_of_mut!(BACKBUFFER).cast::<u32>(),
            info,
        })
    }

    pub fn width(&self) -> u32 {
        self.info.width
    }

    pub fn height(&self) -> u32 {
        self.info.height
    }

    pub fn fill_rect(&mut self, x: u32, y: u32, width: u32, height: u32, color: Color) {
        let right = x.saturating_add(width).min(self.info.width);
        let bottom = y.saturating_add(height).min(self.info.height);
        for pixel_y in y.min(bottom)..bottom {
            for pixel_x in x.min(right)..right {
                self.draw_pixel(pixel_x, pixel_y, color);
            }
        }
    }

    pub fn line(&mut self, start_x: i32, start_y: i32, end_x: i32, end_y: i32, color: Color) {
        let mut x = start_x;
        let mut y = start_y;
        let delta_x = (end_x - start_x).abs();
        let step_x = if start_x < end_x { 1 } else { -1 };
        let delta_y = -(end_y - start_y).abs();
        let step_y = if start_y < end_y { 1 } else { -1 };
        let mut error = delta_x + delta_y;

        loop {
            if x >= 0 && y >= 0 {
                self.draw_pixel(x as u32, y as u32, color);
            }
            if x == end_x && y == end_y {
                break;
            }
            let twice_error = 2 * error;
            if twice_error >= delta_y {
                error += delta_y;
                x += step_x;
            }
            if twice_error <= delta_x {
                error += delta_x;
                y += step_y;
            }
        }
    }

    pub fn draw_pixel(&mut self, x: u32, y: u32, color: Color) {
        if x >= self.info.width || y >= self.info.height {
            return;
        }

        let packed = (scale_channel(color.red, self.info.red) << self.info.red.shift)
            | (scale_channel(color.green, self.info.green) << self.info.green.shift)
            | (scale_channel(color.blue, self.info.blue) << self.info.blue.shift);
        let offset = y as usize * BACKBUFFER_WIDTH + x as usize;
        unsafe { self.back.add(offset).write(packed); }
    }

    pub fn present(&mut self) {
        self.present_rect(0, 0, self.info.width, self.info.height);
    }

    pub fn present_rect(&mut self, x: u32, y: u32, width: u32, height: u32) {
        let bytes_per_pixel = (self.info.bits_per_pixel / 8) as usize;
        let right = x.saturating_add(width).min(self.info.width);
        let bottom = y.saturating_add(height).min(self.info.height);
        for pixel_y in y.min(bottom)..bottom {
            for pixel_x in x.min(right)..right {
                let source = pixel_y as usize * BACKBUFFER_WIDTH + pixel_x as usize;
                let target = pixel_y as usize * self.info.pitch as usize + pixel_x as usize * bytes_per_pixel;
                let pixel = unsafe { self.back.add(source).read() };
                for byte_index in 0..bytes_per_pixel {
                    unsafe {
                        ptr::write_volatile(
                            self.front.add(target + byte_index),
                            (pixel >> (byte_index * 8)) as u8,
                        );
                    }
                }
            }
        }
    }
}

fn scale_channel(value: u8, field: ColorField) -> u32 {
    let maximum = (1u64 << field.width) - 1;
    ((value as u64 * maximum + 127) / 255) as u32
}
