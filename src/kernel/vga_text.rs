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

const VGA_WIDTH: usize = 80;
const VGA_HEIGHT: usize = 25;
const VGA_BUFFER: *mut u16 = 0xB8000 as *mut u16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Color {
    Black = 0,
    Blue = 1,
    Green = 2,
    Cyan = 3,
    Red = 4,
    Magenta = 5,
    Brown = 6,
    LightGray = 7,
    DarkGray = 8,
    LightBlue = 9,
    LightGreen = 10,
    LightCyan = 11,
    LightRed = 12,
    LightMagenta = 13,
    Yellow = 14,
    White = 15,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        match (r, g, b) {
            (0, 0, 0) => Color::Black,
            (0, 0, 255) => Color::Blue,
            (0, 255, 0) => Color::Green,
            (0, 255, 255) => Color::Cyan,
            (255, 0, 0) => Color::Red,
            (255, 0, 255) => Color::Magenta,
            (165, 42, 42) => Color::Brown,
            (192, 192, 192) => Color::LightGray,
            (128, 128, 128) => Color::DarkGray,
            (0, 0, 255) => Color::LightBlue,
            (0, 255, 0) => Color::LightGreen,
            (0, 255, 255) => Color::LightCyan,
            (255, 0, 0) => Color::LightRed,
            (255, 0, 255) => Color::LightMagenta,
            (255, 255, 0) => Color::Yellow,
            (255, 255, 255) => Color::White,
            _ => Color::White,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct VgaWriter {
    column: usize,
    row: usize,
    color: u8,
}

impl VgaWriter {
    pub const fn new() -> Self {
        Self {
            column: 0,
            row: 0,
            color: Self::color_code(Color::White, Color::Black),
        }
    }

    pub fn clear(&mut self) {
        for row in 0..VGA_HEIGHT {
            for col in 0..VGA_WIDTH {
                self.write_cell(row, col, b' ', self.color);
            }
        }
        self.column = 0;
        self.row = 0;
    }

    pub fn set_color(&mut self, fg: Color, bg: Color) {
        self.color = Self::color_code(fg, bg);
    }

    pub fn write_byte(&mut self, byte: u8) {
        match byte {
            b'\n' => self.new_line(),
            b'\r' => self.column = 0,
            0x08 => self.backspace(),
            byte => {
                if self.column >= VGA_WIDTH {
                    self.new_line();
                }
                self.write_cell(self.row, self.column, byte, self.color);
                self.column += 1;
            }
        }
    }

    pub fn write_string(&mut self, s: &str) {
        for byte in s.bytes() {
            self.write_byte(byte);
        }
    }

    fn new_line(&mut self) {
        self.column = 0;
        self.row += 1;
        if self.row >= VGA_HEIGHT {
            self.scroll_up();
        }
    }

    fn backspace(&mut self) {
        if self.column > 0 {
            self.column -= 1;
            self.write_cell(self.row, self.column, b' ', self.color);
        }
    }

    fn scroll_up(&mut self) {
        for row in 1..VGA_HEIGHT {
            for col in 0..VGA_WIDTH {
                let src = row * VGA_WIDTH + col;
                let dst = (row - 1) * VGA_WIDTH + col;
                unsafe { ptr::copy(VGA_BUFFER.add(src), VGA_BUFFER.add(dst), 1); }
            }
        }
        self.row = VGA_HEIGHT - 1;
        for col in 0..VGA_WIDTH {
            self.write_cell(self.row, col, b' ', self.color);
        }
    }

    fn write_cell(&mut self, row: usize, col: usize, byte: u8, color: u8) {
        let index = row * VGA_WIDTH + col;
        unsafe { VGA_BUFFER.add(index).write_volatile(((color as u16) << 8) | (byte as u16)); }
    }

    const fn color_code(fg: Color, bg: Color) -> u8 {
        (bg as u8) << 4 | (fg as u8)
    }

    pub fn set_cursor(&mut self, row: usize, col: usize) {
        self.row = row.min(VGA_HEIGHT - 1);
        self.column = col.min(VGA_WIDTH - 1);
    }

    pub fn draw_box(&mut self, x1: usize, y1: usize, x2: usize, y2: usize, fg: Color, bg: Color) {
        let color = Self::color_code(fg, bg);
        for x in x1..=x2 {
            self.write_cell(y1, x, 0xC4, color); // top
            self.write_cell(y2, x, 0xC4, color); // bottom
        }
        for y in y1..=y2 {
            self.write_cell(y, x1, 0xB3, color); // left
            self.write_cell(y, x2, 0xB3, color); // right
        }
        self.write_cell(y1, x1, 0xDA, color); // top-left
        self.write_cell(y1, x2, 0xBF, color); // top-right
        self.write_cell(y2, x1, 0xC0, color); // bottom-left
        self.write_cell(y2, x2, 0xD9, color); // bottom-right
    }

    pub fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, fg: Color, bg: Color) {
        let color = Self::color_code(fg, bg);
        for dy in 0..h {
            for dx in 0..w {
                self.write_cell(y + dy, x + dx, b' ', color);
            }
        }
    }
}

static mut VGA_WRITER: VgaWriter = VgaWriter::new();

pub fn vga_writer() -> &'static mut VgaWriter {
    unsafe { &mut VGA_WRITER }
}

pub fn init_vga() {
    unsafe { VGA_WRITER.clear(); }
}