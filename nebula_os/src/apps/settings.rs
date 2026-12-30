use crate::vga::{Color, ColorCode, ScreenChar};
use crate::window_manager::wm::Window;
use alloc::vec::Vec;
use alloc::borrow::ToOwned;

pub fn create_window() -> Window {
    let w = Window::new("Settings".to_owned(), 5, 0, 60, 20);
    w
}
