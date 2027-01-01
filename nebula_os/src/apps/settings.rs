use crate::vga::{Color, ColorCode, ScreenChar};
use crate::window_manager::wm::Window;
use alloc::borrow::ToOwned;

pub fn create_window() -> Window {
    let mut window = Window::new("Settings".to_owned(), 5, 0, 60, 20);
    refresh(&mut window, false, true);
    window
}

pub fn refresh(window: &mut Window, aurora_wallpaper: bool, cursor_visible: bool) {
    for row in &mut window.contents {
        row.fill(ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Black)));
    }

    let wallpaper_line = if aurora_wallpaper {
        "1  Wallpaper: Aurora"
    } else {
        "1  Wallpaper: Nebula"
    };
    let pointer_line = if cursor_visible {
        "2  Mouse pointer: Visible"
    } else {
        "2  Mouse pointer: Hidden"
    };
    let lines = [
        ("System appearance", Color::LightCyan),
        (wallpaper_line, Color::White),
        (pointer_line, Color::White),
        ("Display: GRUB automatic mode", Color::LightGray),
        ("Input: PS/2 mouse and keyboard", Color::LightGray),
        ("Select an option with 1 or 2", Color::Yellow),
    ];
    for (row, (text, color)) in lines.iter().enumerate() {
        write_line(window, row, text, *color);
    }
    window.current_line = 0;
    window.cursor_pos = 0;
}

fn write_line(window: &mut Window, row: usize, text: &str, foreground: Color) {
    if row >= window.contents.len() {
        return;
    }
    for (column, character) in text.bytes().take(window.width).enumerate() {
        window.contents[row][column] =
            ScreenChar::new(character, ColorCode::new(foreground, Color::Black));
    }
}
