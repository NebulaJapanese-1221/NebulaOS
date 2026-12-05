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

const HISTORY_LINES: usize = 8;
const LINE_CAPACITY: usize = 48;
const INPUT_CAPACITY: usize = 64;

pub struct TerminalApp {
    lines: [[u8; LINE_CAPACITY]; HISTORY_LINES],
    lengths: [u8; HISTORY_LINES],
    line_count: usize,
    input: [u8; INPUT_CAPACITY],
    input_len: usize,
}

impl TerminalApp {
    pub fn new() -> Self {
        let mut app = Self {
            lines: [[0; LINE_CAPACITY]; HISTORY_LINES],
            lengths: [0; HISTORY_LINES],
            line_count: 0,
            input: [0; INPUT_CAPACITY],
            input_len: 0,
        };
        app.push_line(b"NEBULAOS TERMINAL");
        app.push_line(b"TYPE HELP FOR COMMANDS");
        app
    }

    pub fn handle_key(&mut self, byte: u8) {
        match byte {
            b'\n' | b'\r' => self.submit(),
            8 | 127 => self.input_len = self.input_len.saturating_sub(1),
            0x20..=0x7E if self.input_len < INPUT_CAPACITY => {
                self.input[self.input_len] = byte.to_ascii_uppercase();
                self.input_len += 1;
            }
            _ => {}
        }
    }

    pub fn render(&self, surface: &mut FramebufferWriter, window: WindowRect) {
        let x = window.x + 14;
        let y = window.y + 48;
        let width = window.width.saturating_sub(28);
        let height = window.height.saturating_sub(60);
        surface.fill_rect(x, y, width, height, Color::rgb(13, 20, 23));
    surface.fill_rect(x, y, width, 1, Color::rgb(52, 72, 73));
        let visible_lines = height.saturating_sub(34) / 18;
        let shown = self.line_count.min(visible_lines as usize);
        let first = self.line_count.saturating_sub(shown);
        for row in 0..shown {
            let index = (first + row) % HISTORY_LINES;
            let color = if row + first == 0 { Color::rgb(105, 218, 185) } else { Color::rgb(226, 234, 224) };
            crate::userspace::desktop::draw_text(
                surface,
                x + 12,
                y + 12 + row as u32 * 18,
                1,
                &self.lines[index][..self.lengths[index] as usize],
                color,
            );
        }

        let prompt_y = y + height.saturating_sub(24);
        surface.fill_rect(x + 8, prompt_y - 6, width.saturating_sub(16), 1, Color::rgb(52, 72, 73));
        crate::userspace::desktop::draw_text(surface, x + 12, prompt_y, 1, b">", Color::rgb(105, 218, 185));
    crate::userspace::desktop::draw_text(surface, x + 24, prompt_y, 1, &self.input[..self.input_len], Color::rgb(244, 242, 232));
    }

    fn submit(&mut self) {
        let command = self.input;
        let length = self.input_len;
        self.input_len = 0;
        self.input.fill(0);
        if length == 0 {
            return;
        }

        self.push_line(b">");
        self.push_line(&command[..length]);
        if equals(&command[..length], b"HELP") {
            self.push_line(b"HELP  VERSION  CLEAR");
        } else if equals(&command[..length], b"VERSION") {
            self.push_line(b"NEBULAOS V0.0.1-DEV1");
        } else if equals(&command[..length], b"CLEAR") {
            self.lines = [[0; LINE_CAPACITY]; HISTORY_LINES];
            self.lengths = [0; HISTORY_LINES];
            self.line_count = 0;
        } else {
            self.push_line(b"COMMAND NOT FOUND - TYPE HELP");
        }
    }

    fn push_line(&mut self, bytes: &[u8]) {
        let index = self.line_count % HISTORY_LINES;
        self.lines[index] = [0; LINE_CAPACITY];
        let length = bytes.len().min(LINE_CAPACITY);
        self.lines[index][..length].copy_from_slice(&bytes[..length]);
        self.lengths[index] = length as u8;
        self.line_count = self.line_count.saturating_add(1);
    }
}

fn equals(left: &[u8], right: &[u8]) -> bool {
    left.eq_ignore_ascii_case(right)
}
