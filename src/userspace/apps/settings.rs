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

const CATEGORIES: [&[u8]; 8] = [
    b"DISPLAY",
    b"APPEARANCE",
    b"WALLPAPER",
    b"SOUND",
    b"KEYBOARD",
    b"MOUSE",
    b"NETWORK",
    b"ABOUT",
];
const SIDEBAR_TOP: u32 = 58;
const CATEGORY_HEIGHT: u32 = 34;
const VISIBLE_CATEGORIES: usize = 6;

pub struct SettingsApp {
    accent_index: u8,
    high_contrast: bool,
    selected_category: usize,
    category_offset: usize,
    scale_index: u8,
    sound_enabled: bool,
    pointer_speed: u8,
}

impl SettingsApp {
    pub const fn new() -> Self {
        Self {
            accent_index: 0,
            high_contrast: false,
            selected_category: 0,
            category_offset: 0,
            scale_index: 1,
            sound_enabled: true,
            pointer_speed: 1,
        }
    }

    pub fn accent(&self) -> Color {
        match self.accent_index {
            1 => Color::rgb(247, 177, 82),
            2 => Color::rgb(102, 181, 232),
            3 => Color::rgb(234, 107, 92),
            _ => Color::rgb(105, 218, 185),
        }
    }

    pub fn high_contrast(&self) -> bool {
        self.high_contrast
    }

    pub fn render(&self, surface: &mut FramebufferWriter, window: WindowRect) {
        let accent = self.accent();
        let ink = Color::rgb(26, 34, 39);
        let paper = if self.high_contrast { Color::rgb(8, 12, 14) } else { Color::rgb(244, 242, 232) };
        let muted = if self.high_contrast { Color::rgb(196, 209, 211) } else { Color::rgb(104, 119, 122) };
        let card = if self.high_contrast { Color::rgb(23, 31, 35) } else { Color::rgb(255, 254, 248) };
        let border = if self.high_contrast { Color::rgb(81, 99, 103) } else { Color::rgb(215, 218, 207) };

        surface.fill_rect(window.x + 1, window.y + 42, window.width.saturating_sub(2), window.height.saturating_sub(43), paper);
        let sidebar_x = window.x + 12;
        let sidebar_y = window.y + SIDEBAR_TOP;
        let sidebar_width = 148;
        let sidebar_height = window.height.saturating_sub(SIDEBAR_TOP + 16);
        surface.fill_rect(sidebar_x, sidebar_y, sidebar_width, sidebar_height, card);
        surface.fill_rect(sidebar_x + sidebar_width, sidebar_y, 1, sidebar_height, border);
        draw_text(surface, sidebar_x + 12, sidebar_y + 12, 1, b"SYSTEM", muted);

        let list_y = sidebar_y + 34;
        let list_height = sidebar_height.saturating_sub(72);
        let visible = ((list_height / CATEGORY_HEIGHT).max(1) as usize).min(VISIBLE_CATEGORIES);
        let max_offset = CATEGORIES.len().saturating_sub(visible);
        let first = self.category_offset.min(max_offset);
        for visible_index in 0..visible {
            let category_index = first + visible_index;
            let row_y = list_y + visible_index as u32 * CATEGORY_HEIGHT;
            if category_index == self.selected_category {
                surface.fill_rect(sidebar_x + 7, row_y, sidebar_width - 15, 29, Color::rgb(228, 233, 221));
                surface.fill_rect(sidebar_x + 7, row_y, 3, 29, accent);
            }
            let icon_color = category_color(category_index);
            surface.fill_rect(sidebar_x + 17, row_y + 10, 9, 9, icon_color);
            draw_text(surface, sidebar_x + 34, row_y + 11, 1, CATEGORIES[category_index], ink);
        }

        let footer_y = sidebar_y + sidebar_height.saturating_sub(30);
        draw_text(surface, sidebar_x + 12, footer_y, 1, b"UP", muted);
        surface.line((sidebar_x + 38) as i32, (footer_y + 5) as i32, (sidebar_x + 42) as i32, (footer_y + 1) as i32, accent);
        surface.line((sidebar_x + 42) as i32, (footer_y + 1) as i32, (sidebar_x + 46) as i32, (footer_y + 5) as i32, accent);
        draw_text(surface, sidebar_x + 72, footer_y, 1, b"DOWN", muted);
        surface.line((sidebar_x + 112) as i32, (footer_y + 1) as i32, (sidebar_x + 116) as i32, (footer_y + 5) as i32, accent);
        surface.line((sidebar_x + 116) as i32, (footer_y + 5) as i32, (sidebar_x + 120) as i32, (footer_y + 1) as i32, accent);
        let track_x = sidebar_x + sidebar_width - 9;
        surface.fill_rect(track_x, list_y, 2, list_height, border);
        let thumb_height = (list_height * visible as u32 / CATEGORIES.len() as u32).max(18);
        let thumb_range = list_height.saturating_sub(thumb_height);
        let thumb_y = list_y + if max_offset == 0 { 0 } else { thumb_range * first as u32 / max_offset as u32 };
        surface.fill_rect(track_x - 2, thumb_y, 6, thumb_height, accent);

        let content_x = window.x + 180;
        let content_width = window.width.saturating_sub(204);
        draw_text(surface, content_x, window.y + 66, 1, b"SETTINGS", accent);
        draw_text(surface, content_x, window.y + 87, 2, CATEGORIES[self.selected_category], ink);
        surface.fill_rect(content_x, window.y + 111, content_width.min(280), 1, border);
        self.render_category(surface, content_x, window.y + 128, content_width, accent, ink, muted, card, border);
    }

    pub fn handle_click(&mut self, window_x: u32, window_y: u32, x: u32, y: u32) -> bool {
        let local_x = x.saturating_sub(window_x);
        let local_y = y.saturating_sub(window_y);
        let list_y = SIDEBAR_TOP + 34;
        let list_height = 360u32.saturating_sub(SIDEBAR_TOP + 16 + 72);
        let visible = ((list_height / CATEGORY_HEIGHT).max(1) as usize).min(VISIBLE_CATEGORIES);
        let max_offset = CATEGORIES.len().saturating_sub(visible);
        let offset = self.category_offset.min(max_offset);

        if (12..160).contains(&local_x) && (list_y..list_y + visible as u32 * CATEGORY_HEIGHT).contains(&local_y) {
            let row = ((local_y - list_y) / CATEGORY_HEIGHT) as usize;
            if let Some(selected) = offset.checked_add(row).filter(|index| *index < CATEGORIES.len()) {
                self.selected_category = selected;
                return true;
            }
        }

        if (12..160).contains(&local_x) && (314..344).contains(&local_y) {
            let next = if local_x < 76 {
                self.category_offset.saturating_sub(1)
            } else {
                self.category_offset.saturating_add(1).min(max_offset)
            };
            let changed = next != self.category_offset;
            self.category_offset = next;
            return changed;
        }

        let content_y = local_y.saturating_sub(128);
        let content_x = local_x.saturating_sub(180);
        match self.selected_category {
            0 => {
                if (26..66).contains(&content_y) && content_x < 170 {
                    self.scale_index = (self.scale_index + 1) % 3;
                    return true;
                }
                if (86..132).contains(&content_y) && content_x < 180 {
                    self.high_contrast = !self.high_contrast;
                    return true;
                }
            }
            1 => {
                if (30..78).contains(&content_y) {
                    let index = (content_x / 42) as usize;
                    if index < 4 {
                        self.accent_index = index as u8;
                        return true;
                    }
                }
                if (104..148).contains(&content_y) && content_x < 190 {
                    self.high_contrast = !self.high_contrast;
                    return true;
                }
            }
            3 if (30..80).contains(&content_y) => {
                self.sound_enabled = !self.sound_enabled;
                return true;
            }
            5 if (30..80).contains(&content_y) => {
                self.pointer_speed = (self.pointer_speed + 1) % 3;
                return true;
            }
            _ => {}
        }
        false
    }

    pub fn handle_scroll(&mut self, window_x: u32, window_y: u32, x: u32, y: u32, delta: i8) -> bool {
        let local_x = x.saturating_sub(window_x);
        let local_y = y.saturating_sub(window_y);
        if !(0..160).contains(&local_x) || !(SIDEBAR_TOP..350).contains(&local_y) || delta == 0 {
            return false;
        }
        let max_offset = CATEGORIES.len().saturating_sub(VISIBLE_CATEGORIES);
        let next = if delta > 0 {
            self.category_offset.saturating_sub(delta as usize)
        } else {
            self.category_offset.saturating_add(delta.unsigned_abs() as usize).min(max_offset)
        };
        let changed = next != self.category_offset;
        self.category_offset = next;
        changed
    }

    fn render_category(
        &self,
        surface: &mut FramebufferWriter,
        x: u32,
        y: u32,
        width: u32,
        accent: Color,
        ink: Color,
        muted: Color,
        card: Color,
        border: Color,
    ) {
        match self.selected_category {
            0 => {
                setting_row(surface, x, y, width, b"DISPLAY SCALE", b"100%", accent, ink, muted, card, border);
                setting_row(surface, x, y + 66, width, b"HIGH CONTRAST", if self.high_contrast { b"ON" } else { b"OFF" }, accent, ink, muted, card, border);
            }
            1 => {
                draw_text(surface, x, y, 1, b"ACCENT COLOR", muted);
                let colors = [Color::rgb(105, 218, 185), Color::rgb(247, 177, 82), Color::rgb(102, 181, 232), Color::rgb(234, 107, 92)];
                for (index, color) in colors.iter().enumerate() {
                    let swatch_x = x + index as u32 * 42;
                    surface.fill_rect(swatch_x, y + 22, 30, 30, *color);
                    if self.accent_index as usize == index {
                        surface.fill_rect(swatch_x - 2, y + 20, 34, 2, ink);
                        surface.fill_rect(swatch_x - 2, y + 52, 34, 2, ink);
                    }
                }
                setting_row(surface, x, y + 78, width, b"HIGH CONTRAST", if self.high_contrast { b"ON" } else { b"OFF" }, accent, ink, muted, card, border);
            }
            2 => {
                draw_text(surface, x, y, 1, b"DESKTOP SCENE", muted);
                setting_row(surface, x, y + 20, width, b"CONSTRUCTION", b"ACTIVE", accent, ink, muted, card, border);
            }
            3 => setting_row(surface, x, y, width, b"SYSTEM SOUNDS", if self.sound_enabled { b"ON" } else { b"OFF" }, accent, ink, muted, card, border),
            4 => {
                setting_row(surface, x, y, width, b"KEY REPEAT", b"NORMAL", accent, ink, muted, card, border);
                draw_text(surface, x, y + 72, 1, b"SET-1 SCANCODE INPUT", muted);
            }
            5 => setting_row(surface, x, y, width, b"POINTER SPEED", match self.pointer_speed { 0 => b"SLOW", 2 => b"FAST", _ => b"NORMAL" }, accent, ink, muted, card, border),
            6 => {
                setting_row(surface, x, y, width, b"NETWORK", b"OFFLINE", accent, ink, muted, card, border);
                draw_text(surface, x, y + 72, 1, b"NO NETWORK DEVICE", muted);
            }
            _ => {
                draw_text(surface, x, y, 2, b"NEBULAOS", ink);
                draw_text(surface, x, y + 36, 1, b"EARLY ACCESS BUILD", muted);
                draw_text(surface, x, y + 60, 1, b"X86 64 BIT / MULTIBOOT2", muted);
            }
        }
    }
}

fn category_color(index: usize) -> Color {
    match index {
        0 => Color::rgb(77, 156, 169),
        1 => Color::rgb(208, 127, 66),
        2 => Color::rgb(95, 155, 110),
        3 => Color::rgb(172, 111, 139),
        4 => Color::rgb(112, 132, 186),
        5 => Color::rgb(65, 156, 143),
        6 => Color::rgb(190, 143, 67),
        _ => Color::rgb(102, 118, 125),
    }
}

fn setting_row(surface: &mut FramebufferWriter, x: u32, y: u32, width: u32, label: &[u8], value: &[u8], accent: Color, ink: Color, muted: Color, card: Color, border: Color) {
    surface.fill_rect(x, y, width.min(310), 54, card);
    surface.fill_rect(x, y, width.min(310), 1, border);
    surface.fill_rect(x, y + 53, width.min(310), 1, border);
    draw_text(surface, x + 12, y + 12, 1, label, ink);
    draw_text(surface, x + 12, y + 31, 1, b"SELECT TO CHANGE", muted);
    surface.fill_rect(x + width.min(310).saturating_sub(76), y + 15, 62, 24, accent);
    draw_text(surface, x + width.min(310).saturating_sub(68), y + 23, 1, value, Color::rgb(26, 34, 39));
}

fn draw_text(surface: &mut FramebufferWriter, mut x: u32, y: u32, scale: u32, bytes: &[u8], color: Color) {
    for byte in bytes {
        let rows = glyph(*byte);
        for (row_index, bits) in rows.iter().enumerate() {
            for column in 0..5 {
                if bits & (1 << (4 - column)) != 0 {
                    surface.fill_rect(x + column * scale, y + row_index as u32 * scale, scale, scale, color);
                }
            }
        }
        x += 6 * scale;
    }
}

fn glyph(byte: u8) -> [u8; 7] {
    match byte {
        b'A' => [14,17,17,31,17,17,17], b'B' => [30,17,17,30,17,17,30],
        b'C' => [14,17,16,16,16,17,14], b'D' => [30,17,17,17,17,17,30],
        b'E' => [31,16,16,30,16,16,31], b'F' => [31,16,16,30,16,16,16],
        b'G' => [14,17,16,23,17,17,15], b'H' => [17,17,17,31,17,17,17],
        b'I' => [31,4,4,4,4,4,31], b'J' => [7,2,2,2,18,18,12],
        b'K' => [17,18,20,24,20,18,17], b'L' => [16,16,16,16,16,16,31],
        b'M' => [17,27,21,21,17,17,17], b'N' => [17,25,21,19,17,17,17],
        b'O' => [14,17,17,17,17,17,14], b'P' => [30,17,17,30,16,16,16],
        b'Q' => [14,17,17,17,21,18,13], b'R' => [30,17,17,30,20,18,17],
        b'S' => [15,16,16,14,1,1,30], b'T' => [31,4,4,4,4,4,4],
        b'U' => [17,17,17,17,17,17,14], b'V' => [17,17,17,17,17,10,4],
        b'W' => [17,17,17,21,21,21,10], b'X' => [17,17,10,4,10,17,17],
        b'Y' => [17,17,10,4,4,4,4], b'Z' => [31,1,2,4,8,16,31],
        b'0' => [14,17,19,21,25,17,14], b'1' => [4,12,4,4,4,4,14],
        b'2' => [14,17,1,2,4,8,31], b'3' => [30,1,1,14,1,1,30],
        b'4' => [2,6,10,18,31,2,2], b'5' => [31,16,16,30,1,1,30],
        b'6' => [14,16,16,30,17,17,14], b'7' => [31,1,2,4,8,8,8],
        b'8' => [14,17,17,14,17,17,14], b'9' => [14,17,17,15,1,1,14],
        b'%' => [17,2,4,8,17,0,0], b'/' => [1,2,2,4,8,8,16],
        b'-' => [0,0,0,31,0,0,0], b' ' => [0;7], _ => [0;7],
    }
}