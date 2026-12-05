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

pub mod window_manager;

use crate::kernel::framebuffer::{Color, FramebufferWriter};
use crate::userspace::apps::settings::SettingsApp;
use crate::userspace::apps::terminal::TerminalApp;
use crate::userspace::apps::file_manager::FileManagerApp;
use self::window_manager::{WindowManager, WindowRect};

pub fn render(
    surface: &mut FramebufferWriter,
    manager: &WindowManager,
    settings: &SettingsApp,
    terminal: &TerminalApp,
    file_manager: &FileManagerApp,
) {
    let high_contrast = settings.high_contrast();
    draw_background(surface, high_contrast);
    draw_top_bar(surface, settings.accent(), high_contrast);
    draw_identity(surface, settings.accent(), high_contrast);

    if manager.launcher_open() {
        draw_launcher(surface, settings.accent(), high_contrast);
    }
    if let Some(window) = manager.settings_window() {
        draw_window_frame(surface, window, settings.accent(), b"SETTINGS");
        settings.render(surface, window);
    }
    if let Some(window) = manager.terminal_window() {
        draw_window_frame(surface, window, settings.accent(), b"TERMINAL");
        terminal.render(surface, window);
    }
    if let Some(window) = manager.file_manager_window() {
        draw_window_frame(surface, window, settings.accent(), b"FILE MANAGER");
        file_manager.render(surface, window);
    }

    let (pointer_x, pointer_y) = manager.pointer();
    draw_pointer(surface, pointer_x, pointer_y);
}

pub fn render_task_manager(
    surface: &mut FramebufferWriter,
    tasks: &[Task],
    task_count: usize,
) {
    let accent = Color::rgb(105, 218, 185);
    const TASK_WIDTH: u32 = 148;
    const TASK_HEIGHT: u32 = 18;
    const STATUS_HEIGHT: u32 = 34;

    surface.fill_rect(14, 48, TASK_WIDTH.max(1), STATUS_HEIGHT, Color::rgb(13, 20, 23));
    draw_text(surface, 60, 60, 1, b"TASK MANAGER", accent);
    draw_text(surface, 574, 60, 1, b"[Q] CLOSE", Color::rgb(145, 162, 167));

    if task_count > 0 {
        for (i, task) in tasks.iter().enumerate() {
            let task_y = 64 + i as u32 * TASK_HEIGHT.min(task_count as u32).min(TASK_HEIGHT);

            // Background based on status
            let bg_color = match task.status {
                TaskStatus::Pending => Color::rgb(38, 52, 56),
                TaskStatus::Active => Color::rgb(42, 50, 54),
                TaskStatus::Completed => Color::rgb(24, 31, 35),
            };
            surface.fill_rect(20, task_y, TASK_WIDTH.saturating_sub(16), STATUS_HEIGHT, bg_color);

            // Priority indicator
            let priority_color = if task.priority == 0 {
                Color::rgb(63, 72, 69)
            } else if task.priority == 1 {
                Color::rgb(246, 184, 45)
            } else {
                Color::rgb(105, 218, 185)
            };
            surface.fill_rect(26, task_y + STATUS_HEIGHT / 4 - 4, 8, 4, priority_color);

            // Task description
            draw_task_text(surface, 36, task_y + 9, task.description.as_bytes(), Color::rgb(247, 245, 232));

            // Status area
            const STATUS_AREA_RIGHT: u32 = TASK_WIDTH.saturating_sub(60);
            let status_x = 14 + TASK_WIDTH - STATUS_AREA_RIGHT;

            // Click to toggle status (visual indicator)
            match task.status {
                TaskStatus::Pending => {
                    surface.fill_rect(status_x, task_y + 8, 6, 6, Color::rgb(63, 72, 69));
                }
                TaskStatus::Active => {
                    surface.fill_rect(status_x, task_y + 8, 6, 6, Color::rgb(105, 218, 185));
                }
                TaskStatus::Completed => {
                    surface.fill_circle(status_x + 3, task_y + 9, 4, Color::rgb(215, 218, 207));
                }
            }

            // Status labels
            let status_label = match task.status {
                TaskStatus::Pending => b"PENDING",
                TaskStatus::Active => b"ACTIVE",
                TaskStatus::Completed => b"DONE",
            };
            draw_text(surface, 130, task_y + 9, 1, status_label, Color::rgb(250, 252, 249));
        }
    } else {
        draw_help_text(surface, 60, 62, accent);
    }
}

fn draw_task_text(surface: &mut FramebufferWriter, x: u32, y: u32, text: &[u8], color: Color) {
    for byte in text {
        let rows = glyph(*byte);
        for (row_index, bits) in rows.iter().enumerate() {
            for column in 0..5 {
                if bits & (1 << (4 - column)) != 0 {
                    surface.fill_rect(x + column as u32 * 6, y + row_index as u32 * 8, 6, 8, color);
                }
            }
        }
    }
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
    match byte.to_ascii_uppercase() {
        b'A' => [14,17,17,31,17,17,17],
        b'B' => [30,17,17,30,17,17,30],
        b'C' => [14,17,16,16,16,17,14],
        b'D' => [30,17,17,17,17,17,30],
        b'E' => [31,16,16,30,16,16,31],
        b'F' => [31,16,16,30,16,16,16],
        b'G' => [14,17,16,23,17,17,15],
        b'H' => [17,17,17,31,17,17,17],
        b'I' => [31,4,4,4,4,4,31],
        b'J' => [7,2,2,2,18,18,12],
        b'K' => [17,18,20,24,20,18,17],
        b'L' => [16,16,16,16,16,16,31],
        b'M' => [17,27,21,21,17,17,17],
        b'N' => [17,25,21,19,17,17,17],
        b'O' => [14,17,17,17,17,17,14],
        b'P' => [30,17,17,30,16,16,16],
        b'Q' => [14,17,17,17,21,18,13],
        b'R' => [30,17,17,30,20,18,17],
        b'S' => [15,16,16,14,1,1,30],
        b'T' => [31,4,4,4,4,4,4],
        b'U' => [17,17,17,17,17,17,14],
        b'V' => [17,17,17,17,17,10,4],
        b'W' => [17,17,17,21,21,21,10],
        b'X' => [17,17,10,4,10,17,17],
        b'Y' => [17,17,10,4,4,4,4],
        b'Z' => [31,1,2,4,8,16,31],
        b'0' => [14,17,19,21,25,17,14],
        b'1' => [4,12,4,4,4,4,14],
        b'2' => [14,17,1,2,4,8,31],
        b'3' => [30,1,1,14,1,1,30],
        b'4' => [2,6,10,18,31,2,2],
        b'5' => [31,16,16,30,1,1,30],
        b'6' => [14,16,16,30,17,17,14],
        b'7' => [31,1,2,4,8,8,8],
        b'8' => [14,17,17,14,17,17,14],
        b'9' => [14,17,17,15,1,1,14],
        b' ' => [0;7],
        _ => [0;7],
    }
}

fn draw_circle(surface: &mut FramebufferWriter, x: u32, y: u32, radius: u32, color: Color) {
    for dy in -radius as i32..=radius as i32 {
        let dy = dy as u32;
        let x1 = x + (radius - dy) as u32;
        let x2 = x + radius * 2 - (radius - dy) as u32;
        for dx in -(radius - dy) as i32..=(radius - dy) as i32 {
            let dx = dx.abs() as u32;
            surface.fill_rect(x1, y + dy, 4, 1, color);
            if x1 != x2 {
                surface.fill_rect(x2, y + dy, 4, 1, color);
            }
        }
    }
}

fn draw_help_text(surface: &mut FramebufferWriter, x: u32, y: u32, accent: Color) {
    draw_text(surface, x + 8, y + 6, 1, b"NO TASKS - ADD WITH LAUNCHER", Color::rgb(145, 162, 167));
}

pub fn render_boot_screen(surface: &mut FramebufferWriter, progress: u8) {
    let width = surface.width();
    let height = surface.height();
    surface.fill_rect(0, 0, width, height, Color::rgb(25, 30, 30));
    surface.fill_rect(0, 0, width, 8, Color::rgb(12, 15, 15));
    hazard_stripes(surface, 0, 8, width, 12);
    hazard_stripes(surface, 0, height.saturating_sub(20), width, 12);

    let card_width = width.saturating_sub(180).min(520);
    let card_height = 250;
    let card_x = width.saturating_sub(card_width) / 2;
    let card_y = height.saturating_sub(card_height) / 2;
    surface.fill_rect(card_x + 7, card_y + 8, card_width, card_height, Color::rgb(10, 14, 14));
    surface.fill_rect(card_x, card_y, card_width, card_height, Color::rgb(42, 49, 48));
    surface.fill_rect(card_x, card_y, 5, card_height, Color::rgb(244, 184, 45));

    let title_width = 8 * 6 * 5;
    text(surface, card_x + card_width.saturating_sub(title_width) / 2, card_y + 35, 5, b"NEBULAOS", Color::rgb(247, 245, 232));
    text(surface, card_x + 110, card_y + 91, 2, b"UNDER CONSTRUCTION", Color::rgb(247, 184, 45));
    text(surface, card_x + 110, card_y + 127, 1, b"PREPARING YOUR WORKSPACE", Color::rgb(193, 204, 194));
    text(surface, card_x + card_width.saturating_sub(96), card_y + 219, 1, b"v0.0.1-Dev1", Color::rgb(193, 204, 194));

    draw_boot_progress(surface, card_x, card_y, card_width, progress);
    surface.present();
}

pub fn render_boot_progress(surface: &mut FramebufferWriter, progress: u8) {
    let width = surface.width();
    let height = surface.height();
    let card_width = width.saturating_sub(180).min(520);
    let card_x = width.saturating_sub(card_width) / 2;
    let card_y = height.saturating_sub(250) / 2;
    draw_boot_progress(surface, card_x, card_y, card_width, progress);
    surface.present_rect(card_x + 48, card_y + 177, card_width.saturating_sub(96), 43);
}

fn draw_boot_progress(surface: &mut FramebufferWriter, card_x: u32, card_y: u32, card_width: u32, progress: u8) {
    let bar_x = card_x + 48;
    let bar_y = card_y + 177;
    let bar_width = card_width.saturating_sub(96);
    surface.fill_rect(bar_x, bar_y, bar_width, 18, Color::rgb(13, 18, 18));
    surface.fill_rect(bar_x + 2, bar_y + 2, bar_width.saturating_sub(4), 14, Color::rgb(63, 72, 69));
    let filled = bar_width.saturating_sub(4) * progress.min(100) as u32 / 100;
    surface.fill_rect(bar_x + 2, bar_y + 2, filled, 14, Color::rgb(246, 184, 45));
    text(surface, bar_x, bar_y + 29, 1, b"INITIALIZING DEVICES", Color::rgb(193, 204, 194));
    let percentage_x = bar_x + bar_width.saturating_sub(42);
    surface.fill_rect(percentage_x, bar_y + 28, 42, 10, Color::rgb(42, 49, 48));
    draw_percentage(surface, percentage_x, bar_y + 29, progress);
}

fn draw_percentage(surface: &mut FramebufferWriter, mut x: u32, y: u32, value: u8) {
    let hundreds = value / 100;
    let tens = (value / 10) % 10;
    let ones = value % 10;
    if hundreds > 0 {
        text(surface, x, y, 1, &[b'0' + hundreds], Color::rgb(247, 245, 232));
        x += 6;
    }
    if hundreds > 0 || tens > 0 {
        text(surface, x, y, 1, &[b'0' + tens], Color::rgb(247, 245, 232));
        x += 6;
    }
    text(surface, x, y, 1, &[b'0' + ones], Color::rgb(247, 245, 232));
    text(surface, x + 7, y, 1, b"%", Color::rgb(247, 245, 232));
}

fn draw_window_frame(surface: &mut FramebufferWriter, window: WindowRect, accent: Color, title: &[u8]) {
    surface.fill_rect(window.x + 7, window.y + 8, window.width, window.height, Color::rgb(20, 23, 22));
    surface.fill_rect(window.x, window.y, window.width, 42, Color::rgb(32, 39, 39));
    surface.fill_rect(window.x, window.y, 4, 42, accent);
    text(surface, window.x + 20, window.y + 18, 1, title, Color::rgb(249, 246, 232));

    let close_x = window.x + window.width.saturating_sub(34);
    surface.fill_rect(close_x, window.y + 8, 24, 24, Color::rgb(58, 65, 63));
    let close = Color::rgb(249, 246, 232);
    surface.line((close_x + 7) as i32, (window.y + 15) as i32, (close_x + 17) as i32, (window.y + 25) as i32, close);
    surface.line((close_x + 17) as i32, (window.y + 15) as i32, (close_x + 7) as i32, (window.y + 25) as i32, close);
}

fn draw_background(surface: &mut FramebufferWriter, high_contrast: bool) {
    let width = surface.width();
    let height = surface.height();
    for y in 0..height {
        let t = y as u16 * 20 / height.max(1) as u16;
        let color = if high_contrast { Color::rgb(27, 29, 28) } else { Color::rgb((84 + t) as u8, (91 + t) as u8, (86 + t) as u8) };
        surface.fill_rect(0, y, width, 1, color);
    }

    let panel_x = width.saturating_sub(620) / 2;
    let panel_y = 94;
    let panel_width = width.saturating_sub(180).min(620);
    let panel_height = height.saturating_sub(206).min(380);
    surface.fill_rect(panel_x + 9, panel_y + 10, panel_width, panel_height, Color::rgb(24, 27, 26));
    surface.fill_rect(panel_x, panel_y, panel_width, panel_height, Color::rgb(20, 23, 22));
    surface.fill_rect(panel_x + 7, panel_y + 7, panel_width.saturating_sub(14), panel_height.saturating_sub(14), Color::rgb(245, 184, 45));
    hazard_stripes(surface, panel_x + 9, panel_y + 9, panel_width - 18, 19);
    hazard_stripes(surface, panel_x + 9, panel_y + panel_height - 28, panel_width - 18, 19);
    draw_warning_message(surface, panel_x, panel_y, panel_width, panel_height);

    let footer_y = height.saturating_sub(19);
    hazard_stripes(surface, 0, footer_y, width, 19);
}

fn hazard_stripes(surface: &mut FramebufferWriter, x: u32, y: u32, width: u32, height: u32) {
    let yellow = Color::rgb(248, 190, 45);
    let black = Color::rgb(22, 25, 24);
    for row in 0..height {
        let mut start = 0;
        while start < width {
            let phase = (start + row * 2) % 28;
            let run = (if phase < 14 { 14 - phase } else { 28 - phase }).min(width - start);
            let color = if phase < 14 { black } else { yellow };
            surface.fill_rect(x + start, y + row, run, 1, color);
            start += run;
        }
    }
}

fn draw_warning_message(surface: &mut FramebufferWriter, x: u32, y: u32, width: u32, height: u32) {
    let black = Color::rgb(25, 28, 26);
    let orange = Color::rgb(219, 91, 39);
    let title = b"UNDER CONSTRUCTION";
    let title_width = title.len() as u32 * 6 * 4;
    let title_x = x + width.saturating_sub(title_width) / 2;
    let title_y = y + height / 2 - 35;
    text(surface, title_x, title_y, 4, title, black);
    surface.fill_rect(x + 54, title_y + 42, width.saturating_sub(108), 4, orange);
    let detail = b"WORK IN PROGRESS";
    let detail_width = detail.len() as u32 * 6 * 2;
    text(surface, x + width.saturating_sub(detail_width) / 2, title_y + 61, 2, detail, black);
}

fn draw_top_bar(surface: &mut FramebufferWriter, accent: Color, high_contrast: bool) {
    let width = surface.width();
    let bar = if high_contrast { Color::rgb(0, 0, 0) } else { Color::rgb(12, 24, 30) };
    surface.fill_rect(0, 0, width, 48, bar);
    surface.fill_rect(0, 47, width, 1, Color::rgb(92, 113, 116));

    surface.fill_rect(12, 8, 118, 32, Color::rgb(27, 43, 48));
    surface.fill_rect(12, 8, 3, 32, accent);
    surface.fill_rect(25, 16, 7, 7, accent);
    surface.fill_rect(34, 16, 7, 7, Color::rgb(243, 181, 99));
    surface.fill_rect(25, 25, 7, 7, Color::rgb(243, 181, 99));
    surface.fill_rect(34, 25, 7, 7, accent);
    text(surface, 49, 18, 2, b"START", Color::rgb(242, 245, 234));

    text(surface, 154, 19, 1, b"NEBULAOS  v0.0.1-Dev1", Color::rgb(167, 187, 184));
    let right = width.saturating_sub(118);
    surface.fill_rect(right.saturating_sub(16), 21, 6, 6, accent);
    text(surface, right, 19, 1, b"SYSTEM READY", Color::rgb(225, 233, 223));
}

fn draw_identity(surface: &mut FramebufferWriter, accent: Color, high_contrast: bool) {
    let width = surface.width();
    let height = surface.height();
    let title_x = width / 2 - 144;
    let title_y = height / 2 - 38;
    let title = if high_contrast { Color::rgb(255, 255, 255) } else { Color::rgb(238, 242, 230) };
    text(surface, title_x, title_y, 8, b"NEBULA", title);
    surface.fill_rect(title_x + 5, title_y + 76, 80, 3, accent);
    text(surface, title_x + 5, title_y + 100, 2, b"A CLEAR SPACE TO CREATE", Color::rgb(190, 208, 198));
    text(surface, title_x + 5, title_y + 128, 1, b"SELECT START TO OPEN YOUR TOOLS", Color::rgb(142, 171, 165));
}

fn draw_launcher(surface: &mut FramebufferWriter, accent: Color, high_contrast: bool) {
    let width = 270;
    let height = 310;
    surface.fill_rect(13, 57, width + 2, height + 2, Color::rgb(7, 16, 20));
    let panel = if high_contrast { Color::rgb(0, 0, 0) } else { Color::rgb(24, 39, 45) };
    surface.fill_rect(12, 55, width, height, panel);
    surface.fill_rect(12, 55, width, 4, accent);
    text(surface, 30, 75, 2, b"NEBULA", Color::rgb(240, 244, 233));
    text(surface, 30, 99, 1, b"YOUR WORKSPACE", Color::rgb(145, 171, 166));
    surface.fill_rect(28, 120, width - 32, 1, Color::rgb(54, 75, 77));

    surface.fill_rect(24, 128, 244, 42, Color::rgb(38, 58, 61));
    surface.fill_rect(24, 130, 3, 42, accent);
    surface.fill_rect(39, 141, 18, 18, accent);
    surface.fill_rect(43, 145, 10, 10, Color::rgb(24, 39, 45));
    text(surface, 70, 141, 1, b"SETTINGS", Color::rgb(240, 244, 233));
    text(surface, 70, 155, 1, b"PERSONALIZE NEBULAOS", Color::rgb(147, 174, 169));

    surface.fill_rect(24, 176, 244, 42, Color::rgb(38, 58, 61));
    surface.fill_rect(24, 176, 3, 42, Color::rgb(105, 218, 185));
    surface.fill_rect(39, 188, 18, 18, Color::rgb(105, 218, 185));
    surface.fill_rect(43, 192, 10, 10, Color::rgb(24, 39, 45));
    text(surface, 70, 189, 1, b"TERMINAL", Color::rgb(240, 244, 233));
    text(surface, 70, 203, 1, b"RUN BUILT-IN COMMANDS", Color::rgb(147, 174, 169));

    surface.fill_rect(24, 224, 244, 42, Color::rgb(38, 58, 61));
    surface.fill_rect(24, 224, 3, 42, Color::rgb(245, 184, 45));
    surface.fill_rect(39, 236, 18, 18, Color::rgb(245, 184, 45));
    surface.fill_rect(43, 240, 10, 10, Color::rgb(24, 39, 45));
    text(surface, 70, 237, 1, b"FILE MANAGER", Color::rgb(240, 244, 233));
    text(surface, 70, 251, 1, b"BROWSE FILESYSTEM", Color::rgb(147, 174, 169));

    surface.fill_rect(28, 277, width - 32, 1, Color::rgb(54, 75, 77));
    text(surface, 30, 288, 1, b"ESC  CLOSE MENU", Color::rgb(147, 174, 169));

    surface.fill_rect(28, 304, width - 32, 42, Color::rgb(38, 58, 61));
    surface.fill_rect(28, 304, 3, 42, Color::rgb(245, 184, 45));
    surface.fill_rect(43, 316, 18, 18, Color::rgb(245, 184, 45));
    surface.fill_rect(47, 320, 10, 10, Color::rgb(24, 39, 45));
    text(surface, 70, 317, 1, b"TASK MANAGER", Color::rgb(240, 244, 233));
    text(surface, 70, 331, 1, b"MANAGE YOUR TASKS", Color::rgb(147, 174, 169));
}

fn draw_pointer(surface: &mut FramebufferWriter, x: u32, y: u32) {
    let rows = [1u8, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 10, 8, 7, 6, 5, 4];
    let outline = Color::rgb(6, 14, 17);
    let fill = Color::rgb(248, 248, 238);
    for (row, width) in rows.iter().enumerate() {
        let width = *width as u32;
        surface.fill_rect(x, y + row as u32, width + 2, 1, outline);
        if width > 1 {
            surface.fill_rect(x + 1, y + row as u32, width, 1, fill);
        }
    }
    for row in 11..17u32 {
        let stem_x = x + 7 + (row - 11) / 3;
        surface.fill_rect(stem_x, y + row, 5, 1, outline);
        surface.fill_rect(stem_x + 1, y + row, 3, 1, fill);
    }
    surface.line((x + 2) as i32, (y + 3) as i32, (x + 5) as i32, (y + 7) as i32, Color::rgb(105, 218, 185));
}

pub fn draw_text(surface: &mut FramebufferWriter, mut x: u32, y: u32, scale: u32, bytes: &[u8], color: Color) {
    for byte in bytes {
        let rows = glyph(*byte);
        for (row_index, bits) in rows.iter().enumerate() {
            for column in 0..5 {
                if bits & (1 << (4 - column)) != 0 {
                    surface.fill_rect(
                        x + column * scale,
                        y + row_index as u32 * scale,
                        scale,
                        scale,
                        color,
                    );
                }
            }
        }
        x += 6 * scale;
    }
}

fn text(surface: &mut FramebufferWriter, x: u32, y: u32, scale: u32, bytes: &[u8], color: Color) {
    draw_text(surface, x, y, scale, bytes, color);
}

fn glyph(byte: u8) -> [u8; 7] {
    match byte.to_ascii_uppercase() {
        b'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        b'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        b'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        b'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        b'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        b'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        b'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        b'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        b'I' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x1F],
        b'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        b'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        b'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        b'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        b'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        b'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        b'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        b'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        b'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        b'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        b'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        b'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        b'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        b'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        b'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        b'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        b'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        b'0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        b'1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        b'2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        b'3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        b'4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        b'5' => [0x1F, 0x10, 0x10, 0x1E, 0x01, 0x01, 0x1E],
        b'6' => [0x0E, 0x10, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        b'7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        b'8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        b'9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x0E],
        b' ' => [0; 7],
        b'/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        b'%' => [0x11, 0x02, 0x04, 0x08, 0x11, 0x00, 0x00],
        b'.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x06, 0x06],
        b'-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        _ => [0; 7],
    }
}