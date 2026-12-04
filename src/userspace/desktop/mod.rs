pub mod window_manager;

use crate::kernel::framebuffer::{Color, FramebufferWriter};
use crate::userspace::apps::settings::SettingsApp;
use self::window_manager::{WindowManager, WindowRect};

pub fn render(
    surface: &mut FramebufferWriter,
    manager: &WindowManager,
    settings: &SettingsApp,
) {
    let high_contrast = settings.high_contrast();
    draw_background(surface, high_contrast);
    draw_top_bar(surface, settings.accent(), high_contrast);
    draw_identity(surface, settings.accent(), high_contrast);

    if manager.launcher_open() {
        draw_launcher(surface, settings.accent(), high_contrast);
    }
    if let Some(window) = manager.settings_window() {
        draw_settings_window(surface, window, settings);
    }

    let (pointer_x, pointer_y) = manager.pointer();
    draw_pointer(surface, pointer_x, pointer_y);
}

fn draw_background(surface: &mut FramebufferWriter, high_contrast: bool) {
    let width = surface.width();
    let height = surface.height();
    for y in 0..height {
        let t = y as u16 * 255 / height.max(1) as u16;
        let color = if high_contrast {
            Color::rgb((3 + t * 4 / 255) as u8, (10 + t * 8 / 255) as u8, (15 + t * 8 / 255) as u8)
        } else {
            Color::rgb(
                (9 + t * 9 / 255) as u8,
                (24 + t * 20 / 255) as u8,
                (31 + t * 18 / 255) as u8,
            )
        };
        surface.fill_rect(0, y, width, 1, color);
    }

    let far = Color::rgb(28, 62, 66);
    let near = Color::rgb(20, 50, 53);
    let ridge_y = height as i32 * 3 / 5;
    surface.line(0, ridge_y + 105, width as i32 / 3, ridge_y - 10, far);
    surface.line(width as i32 / 3, ridge_y - 10, width as i32 * 2 / 3, ridge_y + 80, far);
    surface.line(width as i32 * 2 / 3, ridge_y + 80, width as i32, ridge_y - 42, far);
    surface.line(0, ridge_y + 170, width as i32 / 2, ridge_y + 24, near);
    surface.line(width as i32 / 2, ridge_y + 24, width as i32, ridge_y + 138, near);

    let glow = Color::rgb(47, 86, 78);
    for offset in 0..52i32 {
        surface.line(
            width as i32 * 2 / 3 + offset * 2,
            ridge_y - 42 + offset,
            width as i32,
            ridge_y - 42 + offset,
            glow,
        );
    }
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

    text(surface, 154, 19, 1, b"NEBULA   /   WORKSPACE 01", Color::rgb(167, 187, 184));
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
    let height = 218;
    surface.fill_rect(13, 57, width + 2, height + 2, Color::rgb(7, 16, 20));
    let panel = if high_contrast { Color::rgb(0, 0, 0) } else { Color::rgb(24, 39, 45) };
    surface.fill_rect(12, 55, width, height, panel);
    surface.fill_rect(12, 55, width, 4, accent);
    text(surface, 30, 75, 2, b"NEBULA", Color::rgb(240, 244, 233));
    text(surface, 30, 99, 1, b"YOUR WORKSPACE", Color::rgb(145, 171, 166));
    surface.fill_rect(28, 120, width - 32, 1, Color::rgb(54, 75, 77));

    surface.fill_rect(24, 130, 244, 42, Color::rgb(38, 58, 61));
    surface.fill_rect(24, 130, 3, 42, accent);
    surface.fill_rect(39, 141, 18, 18, accent);
    surface.fill_rect(43, 145, 10, 10, Color::rgb(24, 39, 45));
    text(surface, 70, 146, 1, b"SETTINGS", Color::rgb(240, 244, 233));
    text(surface, 70, 159, 1, b"PERSONALIZE NEBULAOS", Color::rgb(147, 174, 169));

    surface.fill_rect(28, 184, width - 32, 1, Color::rgb(54, 75, 77));
    text(surface, 30, 204, 1, b"ESC  CLOSE MENU", Color::rgb(147, 174, 169));
}

fn draw_settings_window(surface: &mut FramebufferWriter, window: WindowRect, settings: &SettingsApp) {
    let accent = settings.accent();
    surface.fill_rect(window.x + 8, window.y + 9, window.width, window.height, Color::rgb(5, 14, 18));
    surface.fill_rect(window.x, window.y, window.width, window.height, Color::rgb(23, 38, 44));
    surface.fill_rect(window.x, window.y, window.width, 42, Color::rgb(14, 27, 33));
    surface.fill_rect(window.x, window.y, 3, 42, accent);
    text(surface, window.x + 20, window.y + 17, 1, b"SETTINGS", Color::rgb(240, 244, 233));

    let close_x = window.x + window.width.saturating_sub(34);
    surface.fill_rect(close_x, window.y + 8, 24, 24, Color::rgb(40, 56, 61));
    let close_color = Color::rgb(228, 236, 226);
    surface.line((close_x + 7) as i32, (window.y + 15) as i32, (close_x + 17) as i32, (window.y + 25) as i32, close_color);
    surface.line((close_x + 17) as i32, (window.y + 15) as i32, (close_x + 7) as i32, (window.y + 25) as i32, close_color);

    text(surface, window.x + 28, window.y + 68, 1, b"PERSONALIZATION", accent);
    text(surface, window.x + 28, window.y + 96, 1, b"ACCENT COLOR", Color::rgb(228, 236, 226));
    text(surface, window.x + 28, window.y + 115, 1, b"CHOOSE A COLOR FOR THE DESKTOP", Color::rgb(147, 174, 169));

    let swatches = [
        (Color::rgb(105, 218, 185), 28u32),
        (Color::rgb(247, 177, 82), 70u32),
        (Color::rgb(102, 181, 232), 112u32),
    ];
    for (color, offset) in swatches {
        let x = window.x + offset;
        let y = window.y + 140;
        surface.fill_rect(x, y, 28, 28, color);
        if color.red == accent.red && color.green == accent.green && color.blue == accent.blue {
            surface.fill_rect(x - 3, y - 3, 34, 2, Color::rgb(241, 245, 233));
            surface.fill_rect(x - 3, y + 29, 34, 2, Color::rgb(241, 245, 233));
            surface.fill_rect(x - 3, y - 3, 2, 34, Color::rgb(241, 245, 233));
            surface.fill_rect(x + 29, y - 3, 2, 34, Color::rgb(241, 245, 233));
        }
    }

    surface.fill_rect(window.x + 28, window.y + 191, window.width.saturating_sub(56), 1, Color::rgb(54, 75, 77));
    text(surface, window.x + 28, window.y + 211, 1, b"HIGH CONTRAST", Color::rgb(228, 236, 226));
    text(surface, window.x + 28, window.y + 229, 1, b"INCREASE UI SEPARATION", Color::rgb(147, 174, 169));
    let toggle_x = window.x + window.width.saturating_sub(76);
    let toggle_color = if settings.high_contrast() { accent } else { Color::rgb(70, 89, 91) };
    surface.fill_rect(toggle_x, window.y + 211, 44, 22, toggle_color);
    let knob_x = if settings.high_contrast() { toggle_x + 25 } else { toggle_x + 3 };
    surface.fill_rect(knob_x, window.y + 214, 16, 16, Color::rgb(243, 245, 233));

    surface.fill_rect(window.x + 28, window.y + window.height.saturating_sub(44), window.width.saturating_sub(56), 1, Color::rgb(54, 75, 77));
    text(surface, window.x + 28, window.y + window.height.saturating_sub(27), 1, b"NEBULAOS  /  DISPLAY SETTINGS", Color::rgb(132, 159, 155));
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

fn text(surface: &mut FramebufferWriter, mut x: u32, y: u32, scale: u32, bytes: &[u8], color: Color) {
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

fn glyph(byte: u8) -> [u8; 7] {
    match byte {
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
        b' ' => [0; 7],
        b'/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        _ => [0; 7],
    }
}