use crate::vga::{Color, ColorCode, ScreenChar};
use crate::window_manager::wm::Window;
use crate::time;
use alloc::format;
use alloc::vec::Vec;
use alloc::borrow::ToOwned;

pub fn create_window() -> Window {
    let w = Window::new("Clock".to_owned(), 5, 18, 50, 6);
    w
}

pub fn update_time(w: &mut Window) {
    // Update the clock window's content with the current time.
    // For simplicity, we just clear the first content line and write the time string.
    let t = time::realtime();
    let hours = ((t / 3600.0) % 24.0) as u64;
    let minutes = ((t / 60.0) % 60.0) as u64;
    let seconds = (t % 60.0) as u64;
    let time_str = format!("{:02}:{:02}:{:02}", hours, minutes, seconds);
    // Clear contents rows
    w.contents = alloc::vec![
        alloc::vec![ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Black)); w.width];
        w.height - 1
    ];
    // Write time on first line
    let bytes = time_str.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if i < w.width {
            w.contents[0][i] = ScreenChar::new(b, ColorCode::new(Color::White, Color::Black));
        }
    }
    // Add prompt
    let prompt = b"> ";
    for (i, &b) in prompt.iter().enumerate() {
        if i < w.width {
            w.contents[0][i] = ScreenChar::new(b, ColorCode::new(Color::White, Color::Black));
        }
    }
    w.needs_redraw = true;
}
