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

use crate::kernel::framebuffer::{Color, FramebufferWriter};
use crate::userspace::desktop::window_manager::WindowRect;

#[derive(Clone, Copy)]
enum Operator {
    Add,
    Subtract,
    Multiply,
    Divide,
}

pub struct CalculatorApp {
    accumulator: i64,
    entry: i64,
    entry_digits: u8,
    decimal_places: u8,
    pending: Option<Operator>,
    replace_entry: bool,
    error: bool,
}

const SCALE: i64 = 10_000;

impl CalculatorApp {
    pub const fn new() -> Self {
        Self {
            accumulator: 0,
            entry: 0,
            entry_digits: 0,
            decimal_places: 0,
            pending: None,
            replace_entry: false,
            error: false,
        }
    }

    pub fn handle_key(&mut self, byte: u8) {
        match byte {
            b'0'..=b'9' => self.digit(byte - b'0'),
            b'.' => self.decimal(),
            b'+' => self.operator(Operator::Add),
            b'-' => self.operator(Operator::Subtract),
            b'*' | b'x' | b'X' => self.operator(Operator::Multiply),
            b'/' => self.operator(Operator::Divide),
            b'=' | b'\n' | b'\r' => self.equals(),
            8 | 127 => self.backspace(),
            b'c' | b'C' => self.clear(),
            _ => {}
        }
    }

    pub fn handle_click(&mut self, window: WindowRect, x: u32, y: u32) -> bool {
        let local_x = x.saturating_sub(window.x);
        let local_y = y.saturating_sub(window.y);
        if local_y < 78 || local_x < 16 || local_x >= window.width.saturating_sub(16) {
            return false;
        }

        let key_width = 48u32;
        let gap = 8u32;
        let total_width = key_width * 4 + gap * 3;
        let start_x = window.width.saturating_sub(total_width) / 2;
        let grid_y = 92;
        let cell_height = 44;
        let cell_gap = 8;
        if local_x < start_x || local_x >= start_x + total_width || local_y < grid_y {
            return false;
        }
        let col = ((local_x - start_x) / (key_width + gap)) as usize;
        let row = ((local_y - grid_y) / (cell_height + cell_gap)) as usize;
+        if col > 3 || row > 4 {
+            return false;
+        }
        const KEYS: [[u8; 4]; 5] = [
            [b'C', b'/', b'*', b'-'],
            [b'7', b'8', b'9', b'+'],
            [b'4', b'5', b'6', b'='],
            [b'1', b'2', b'3', b'0'],
            [b'.', b'0', 8, b'='],
        ];
        let key = KEYS[row][col];
        self.handle_key(key);
        true
    }

    pub fn render(&self, surface: &mut FramebufferWriter, window: WindowRect) {
        let x = window.x + 16;
        let width = window.width.saturating_sub(32);
        let display_y = window.y + 48;
        surface.fill_rect(x, display_y, width, 34, Color::rgb(15, 24, 27));
        let display = self.display_text();
        let text_width = display.len() as u32 * 12;
        crate::userspace::desktop::draw_text(
            surface,
            x + width.saturating_sub(text_width).saturating_sub(8),
            display_y + 12,
            2,
            display.as_slice(),
            if self.error { Color::rgb(232, 105, 86) } else { Color::rgb(240, 244, 233) },
        );

        let key_width = 48u32;
        let key_height = 44u32;
        let gap = 8u32;
        let start_x = window.x + window.width.saturating_sub(key_width * 4 + gap * 3) / 2;
        let start_y = window.y + 92;
        const LABELS: [[&[u8]; 4]; 5] = [
            [b"C", b"/", b"X", b"-"],
            [b"7", b"8", b"9", b"+"],
            [b"4", b"5", b"6", b"="],
            [b"1", b"2", b"3", b"0"],
            [b".", b"0", b"BK", b"="],
        ];
        for row in 0..5 {
            for col in 0..4 {
                let key_x = start_x + col as u32 * (key_width + gap);
                let key_y = start_y + row as u32 * (key_height + gap);
                let highlighted = (row == 0 && col > 0) || (row == 2 && col == 3) || (row == 4 && col == 3);
                surface.fill_rect(
                    key_x,
                    key_y,
                    key_width,
                    key_height,
                    if highlighted { Color::rgb(218, 145, 57) } else { Color::rgb(48, 62, 63) },
                );
                let label = LABELS[row][col];
                let label_x = key_x + key_width.saturating_sub(label.len() as u32 * 6) / 2;
                crate::userspace::desktop::draw_text(surface, label_x, key_y + 17, 1, label, Color::rgb(248, 246, 235));
            }
        }
    }

    fn digit(&mut self, digit: u8) {
        if self.error || self.replace_entry {
            self.entry = 0;
            self.entry_digits = 0;
            self.decimal_places = 0;
            self.replace_entry = false;
            self.error = false;
        }
        if self.entry_digits >= 12 {
            return;
        }
        if self.decimal_places == 0 {
            self.entry = self.entry.saturating_mul(10).saturating_add(digit as i64);
        } else if self.decimal_places <= 4 {
            let place = 10i64.pow(4 - self.decimal_places as u32);
            self.entry = self.entry.saturating_add(digit as i64 * place);
            self.decimal_places += 1;
        }
        self.entry_digits += 1;
    }

    fn decimal(&mut self) {
        if self.error || self.replace_entry {
            self.entry = 0;
            self.entry_digits = 0;
            self.replace_entry = false;
            self.error = false;
        }
        if self.decimal_places == 0 {
            self.decimal_places = 1;
        }
    }

    fn operator(&mut self, operator: Operator) {
        if self.error {
            self.clear();
        }
        if let Some(pending) = self.pending {
            if !self.replace_entry && !self.apply(pending) {
                return;
            }
        } else {
            self.accumulator = self.entry;
        }
        self.pending = Some(operator);
        self.replace_entry = true;
    }

    fn equals(&mut self) {
        if let Some(operator) = self.pending.take() {
            if self.apply(operator) {
                self.pending = None;
                self.replace_entry = true;
            }
        }
    }

    fn apply(&mut self, operator: Operator) -> bool {
        let result = match operator {
            Operator::Add => self.accumulator.checked_add(self.entry),
            Operator::Subtract => self.accumulator.checked_sub(self.entry),
            Operator::Multiply => self.accumulator.checked_mul(self.entry).map(|value| value / SCALE),
            Operator::Divide if self.entry != 0 => self.accumulator.checked_mul(SCALE).map(|value| value / self.entry),
            Operator::Divide => None,
        };
        if let Some(result) = result {
            self.accumulator = result;
            self.entry = result;
            self.entry_digits = 1;
            self.decimal_places = 0;
            true
        } else {
            self.error = true;
            self.pending = None;
            false
        }
    }

    fn backspace(&mut self) {
        if self.error || self.replace_entry {
            self.entry = 0;
            self.entry_digits = 0;
            self.decimal_places = 0;
            self.replace_entry = false;
            self.error = false;
        } else if self.decimal_places > 1 {
            self.entry -= self.entry % 10i64.pow(5 - self.decimal_places as u32);
            self.decimal_places -= 1;
            self.entry_digits = self.entry_digits.saturating_sub(1);
        } else {
            self.entry /= 10;
            self.entry_digits = self.entry_digits.saturating_sub(1);
        }
    }

    fn clear(&mut self) {
        self.accumulator = 0;
        self.entry = 0;
        self.entry_digits = 0;
        self.decimal_places = 0;
        self.pending = None;
        self.replace_entry = false;
        self.error = false;
    }

    fn display_text(&self) -> DisplayText {
        let mut output = DisplayText { bytes: [0; 20], len: 0 };
        if self.error {
            output.push_bytes(b"ERROR");
            return output;
        }
        let value = self.entry;
        if value < 0 {
            output.push(b'-');
        }
        let magnitude = value.unsigned_abs();
        let whole = magnitude / SCALE as u64;
        let fraction = magnitude % SCALE as u64;
        output.push_u64(whole);
        if fraction != 0 {
            output.push(b'.');
            let mut divisor = 1000;
            let mut remaining = fraction;
            while divisor > 0 {
                output.push(b'0' + (remaining / divisor) as u8);
                remaining %= divisor;
                divisor /= 10;
            }
            while output.len > 0 && output.bytes[output.len - 1] == b'0' {
                output.len -= 1;
            }
        }
        output
    }
}

struct DisplayText {
    bytes: [u8; 20],
    len: usize,
}

impl DisplayText {
    fn push(&mut self, byte: u8) {
        if self.len < self.bytes.len() {
            self.bytes[self.len] = byte;
            self.len += 1;
        }
    }

    fn push_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.push(byte);
        }
    }

    fn push_u64(&mut self, mut value: u64) {
        let mut digits = [0u8; 20];
        let mut count = 0;
        loop {
            digits[count] = b'0' + (value % 10) as u8;
            count += 1;
            value /= 10;
            if value == 0 { break; }
        }
        while count > 0 {
            count -= 1;
            self.push(digits[count]);
        }
    }

    fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}
