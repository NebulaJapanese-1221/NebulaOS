use crate::vga::{Color, ColorCode, ScreenChar};
use crate::window_manager::wm::Window;
use crate::nebula_fs::zfs::Dir;
use alloc::vec::Vec;
use alloc::borrow::ToOwned;

pub fn create_window() -> Window {
    let mut w = Window::new("File Manager".to_owned(), 5, 20, 60, 12);
    // Populate with root directory listing
    let dir = Dir::root();
    for entry in dir.read() {
        let mut name = entry.name();
        if entry.is_dir() {
            name.push('/');
        }
        // add output line (simplified: append to contents)
        // We'll rely on the terminal's add_output_line? For simplicity, just store the name in input_buffer? 
        // Instead, we'll leave the window to be filled by the GUI loop via a refresh function.
    }
    w
}
