use crate::time;
use crate::vga::{Color, ColorCode, ScreenChar};
use crate::window_manager::wm::Window;
use alloc::borrow::ToOwned;
use alloc::format;
use alloc::vec::Vec;

pub fn create_window() -> Window {
    let mut window = Window::new("Clock".to_owned(), 13, 7, 48, 10);
    write_line(&mut window, 2, 1, "NEBULAOS CLOCK", Color::LightCyan);
    write_line(
        &mut window,
        2,
        4,
        "Open to read the hardware clock.",
        Color::LightGray,
    );
    window
}

pub fn update_time(w: &mut Window) {
    let t = time::realtime();
    let hours = ((t / 3600.0) % 24.0) as u64;
    let minutes = ((t / 60.0) % 60.0) as u64;
    let seconds = (t % 60.0) as u64;
    let time_str = format!("{:02}:{:02}:{:02}", hours, minutes, seconds);
    clear_contents(w);
    write_line(w, 2, 1, "LOCAL TIME", Color::LightCyan);
    write_line(w, 2, 3, &time_str, Color::White);
    write_line(w, 2, 5, "Hardware real-time clock", Color::LightGray);
    w.needs_redraw = true;
}

fn clear_contents(window: &mut Window) {
    for row in &mut window.contents {
        row.fill(ScreenChar::new(
            b' ',
            ColorCode::new(Color::White, Color::Black),
        ));
    }
}

fn write_line(window: &mut Window, column: usize, row: usize, text: &str, color: Color) {
    if let Some(line) = window.contents.get_mut(row) {
        for (offset, character) in text
            .bytes()
            .take(window.width.saturating_sub(column))
            .enumerate()
        {
            line[column + offset] = ScreenChar::new(character, ColorCode::new(color, Color::Black));
        }
    }
}
