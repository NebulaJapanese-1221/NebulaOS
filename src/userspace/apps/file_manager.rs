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
use crate::kernel::vfs::{Vfs, FileType};
use alloc::format;
use alloc::string::{String, ToString};

const MAX_ENTRIES: usize = 64;
const MAX_PATH_LEN: usize = 256;

#[derive(Clone, Copy)]
pub struct FileEntry {
    pub name: [u8; 64],
    pub name_len: u8,
    pub file_type: FileType,
    pub size: u64,
}

impl FileEntry {
    pub const fn empty() -> Self {
        Self {
            name: [0; 64],
            name_len: 0,
            file_type: FileType::Regular,
            size: 0,
        }
    }
}

pub struct FileManagerApp {
    cwd: [u8; MAX_PATH_LEN],
    cwd_len: usize,
    entries: [FileEntry; MAX_ENTRIES],
    entry_count: usize,
    selected: usize,
    scroll_offset: usize,
    vfs: Vfs,
    show_hidden: bool,
    status_message: [u8; 128],
    status_len: usize,
    status_timer: u32,
    renaming: bool,
    rename_buffer: [u8; 64],
    rename_len: usize,
    rename_index: usize,
}

impl FileManagerApp {
    pub fn new() -> Self {
        let mut app = Self {
            cwd: [0; MAX_PATH_LEN],
            cwd_len: 1,
            entries: [FileEntry::empty(); MAX_ENTRIES],
            entry_count: 0,
            selected: 0,
            scroll_offset: 0,
            vfs: Vfs::new(),
            show_hidden: false,
            status_message: [0; 128],
            status_len: 0,
            status_timer: 0,
            renaming: false,
            rename_buffer: [0; 64],
            rename_len: 0,
            rename_index: 0,
        };
        app.cwd[0] = b'/';
        app.refresh();
        app
    }

    pub fn handle_key(&mut self, byte: u8) {
        if self.renaming {
            self.handle_rename_key(byte);
            return;
        }

        match byte {
            b'\n' | b'\r' => self.enter(),
            27 => self.go_up(), // ESC
            b'j' | b'J' | 0x4A => self.move_down(), // Down arrow / J
            b'k' | b'K' | 0x4B => self.move_up(),   // Up arrow / K
            b'h' | b'H' | 0x4D => self.go_up(),     // Left arrow / H
            b'l' | b'L' | 0x4C => self.enter(),     // Right arrow / L
            b'r' | b'R' => self.start_rename(),
            b'd' | b'D' => self.delete_selected(),
            b'n' | b'N' => self.new_file(),
            b'm' | b'M' => self.new_dir(),
            b'c' | b'C' => self.copy_selected(),
            b'v' | b'V' => self.paste(),
            b'x' | b'X' => self.cut_selected(),
            b'/' => self.toggle_hidden(),
            b'b' | b'B' => self.go_up(),
            _ => {}
        }
    }

    fn handle_rename_key(&mut self, byte: u8) {
        match byte {
            b'\n' | b'\r' => self.finish_rename(),
            27 => self.cancel_rename(), // ESC
            8 | 127 => {
                if self.rename_len > 0 {
                    self.rename_len -= 1;
                    self.rename_buffer[self.rename_len] = 0;
                }
            }
            0x20..=0x7E if self.rename_len < 63 => {
                self.rename_buffer[self.rename_len] = byte;
                self.rename_len += 1;
            }
            _ => {}
        }
    }

    pub fn handle_mouse(&mut self, x: u32, y: u32, buttons: u8, window: WindowRect) -> bool {
        let list_y = window.y + 48;
        let item_height = 20;
        let visible_start = self.scroll_offset;

        if buttons & 1 != 0 {
            if y >= list_y {
                let item_index = ((y - list_y) / item_height) as usize + visible_start;
                if item_index < self.entry_count {
                    self.selected = item_index;
                    return true;
                }
            }
        }

        if buttons & 4 != 0 {
            if y >= list_y {
                let item_index = ((y - list_y) / item_height) as usize + visible_start;
                if item_index < self.entry_count {
                    self.selected = item_index;
                    self.enter();
                    return true;
                }
            }
        }

        false
    }

    pub fn handle_scroll(&mut self, delta: i8) {
        if delta > 0 {
            self.move_up();
        } else {
            self.move_down();
        }
    }

    pub fn render(&self, surface: &mut FramebufferWriter, window: WindowRect) {
        let x = window.x + 8;
        let y = window.y + 48;
        let width = window.width.saturating_sub(16);
        let height = window.height.saturating_sub(60);

        surface.fill_rect(x, y, width, height, Color::rgb(18, 22, 21));
        surface.fill_rect(x, y, width, 1, Color::rgb(52, 72, 73));

        let cwd_str = core::str::from_utf8(&self.cwd[..self.cwd_len]).unwrap_or("/");
        crate::userspace::desktop::draw_text(surface, x + 8, y + 4, 1, b"PATH:", Color::rgb(145, 162, 167));
        crate::userspace::desktop::draw_text(surface, x + 50, y + 4, 1, cwd_str.as_bytes(), Color::rgb(226, 234, 224));

        let item_height = 20;
        let visible_items = height.saturating_sub(30) / item_height;

        for i in 0..visible_items as usize {
            let idx = self.scroll_offset + i;
            if idx >= self.entry_count {
                break;
            }

            let entry = &self.entries[idx];
            let item_y = y + 26 + i as u32 * item_height;
            let is_selected = idx == self.selected;

            if is_selected {
                surface.fill_rect(x + 4, item_y, width.saturating_sub(8), item_height - 2, Color::rgb(52, 72, 73));
            }

            let icon = match entry.file_type {
                FileType::Directory => b"[DIR] ",
                FileType::Regular => b"[FILE]",
                FileType::Symlink => b"[LINK]",
                _ => b"[?]   ",
            };
            let icon_color = match entry.file_type {
                FileType::Directory => Color::rgb(105, 218, 185),
                FileType::Regular => Color::rgb(244, 242, 232),
                FileType::Symlink => Color::rgb(246, 184, 45),
                _ => Color::rgb(145, 162, 167),
            };

            let name_color = if is_selected { Color::rgb(244, 242, 232) } else { Color::rgb(226, 234, 224) };

            crate::userspace::desktop::draw_text(surface, x + 12, item_y + 2, 1, icon, icon_color);
            let name_len = entry.name_len as usize;
            crate::userspace::desktop::draw_text(surface, x + 60, item_y + 2, 1, &entry.name[..name_len], name_color);

            if entry.file_type == FileType::Regular {
                let size_str = format_size(entry.size);
                crate::userspace::desktop::draw_text(surface, x + width.saturating_sub(size_str.len() as u32 * 6 + 12), item_y + 2, 1, size_str.as_bytes(), Color::rgb(145, 162, 167));
            }
        }

        let help_y = y + height.saturating_sub(24);
        surface.fill_rect(x + 4, help_y - 4, width.saturating_sub(8), 1, Color::rgb(52, 72, 73));
        let help_text = b"[UP/DOWN] NAV  [ENTER] OPEN  [ESC/B] UP  [R] RENAME  [D] DELETE  [N] NEW FILE  [M] NEW DIR  [/] HIDDEN";
        crate::userspace::desktop::draw_text(surface, x + 8, help_y, 1, help_text, Color::rgb(105, 218, 185));

        if self.status_timer > 0 {
            let status_y = y + height.saturating_sub(42);
            surface.fill_rect(x + 4, status_y - 2, width.saturating_sub(8), 18, Color::rgb(38, 52, 56));
            crate::userspace::desktop::draw_text(surface, x + 8, status_y + 2, 1, &self.status_message[..self.status_len], Color::rgb(246, 184, 45));
        }

        if self.renaming {
            let rename_y = y + height / 2 - 20;
            let rename_width = 300.min(width.saturating_sub(16));
            surface.fill_rect(x + 8, rename_y, rename_width, 40, Color::rgb(20, 28, 27));
            surface.fill_rect(x + 8, rename_y, 3, 40, Color::rgb(105, 218, 185));
            crate::userspace::desktop::draw_text(surface, x + 16, rename_y + 6, 1, b"RENAME TO:", Color::rgb(244, 242, 232));
            crate::userspace::desktop::draw_text(surface, x + 16, rename_y + 22, 1, &self.rename_buffer[..self.rename_len], Color::rgb(105, 218, 185));
            crate::userspace::desktop::draw_text(surface, x + 16, rename_y + 22 + self.rename_len as u32 * 6, 1, b"_", Color::rgb(105, 218, 185));
            crate::userspace::desktop::draw_text(surface, x + 16, rename_y + 34, 1, b"[ENTER] CONFIRM  [ESC] CANCEL", Color::rgb(145, 162, 167));
        }
    }

    pub fn tick(&mut self) {
        if self.status_timer > 0 {
            self.status_timer -= 1;
        }
    }

    fn refresh(&mut self) {
        self.entry_count = 0;
        let cwd_str = core::str::from_utf8(&self.cwd[..self.cwd_len]).unwrap_or("/");
        
        if let Ok(entries) = self.vfs.readdir(cwd_str) {
            let mut filtered: alloc::vec::Vec<_> = entries.into_iter()
                .filter(|e| self.show_hidden || !e.name.starts_with('.'))
                .collect();
            
            filtered.sort_by(|a, b| {
                let a_dir = a.file_type == FileType::Directory;
                let b_dir = b.file_type == FileType::Directory;
                b_dir.cmp(&a_dir).then_with(|| a.name.cmp(&b.name))
            });

            for (i, entry) in filtered.iter().enumerate() {
                if i >= MAX_ENTRIES {
                    break;
                }
                let name_bytes = entry.name.as_bytes();
                let copy_len = name_bytes.len().min(63);
                self.entries[i].name[..copy_len].copy_from_slice(&name_bytes[..copy_len]);
                self.entries[i].name_len = copy_len as u8;
                self.entries[i].file_type = entry.file_type;

                if let Ok(stat) = self.vfs.stat(&format!("{}/{}", cwd_str.trim_end_matches('/'), entry.name)) {
                    self.entries[i].size = stat.size;
                }
                self.entry_count += 1;
            }
        }

        if self.cwd_len > 1 {
            let mut entry = FileEntry::empty();
            entry.name[0] = b'.';
            entry.name[1] = b'.';
            entry.name_len = 2;
            entry.file_type = FileType::Directory;
            entry.size = 0;
            self.entries[self.entry_count] = entry;
            self.entry_count += 1;
        }

        self.selected = 0;
        self.scroll_offset = 0;
    }

    fn move_up(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
            if self.selected < self.scroll_offset {
                self.scroll_offset = self.selected;
            }
        }
    }

    fn move_down(&mut self) {
        if self.selected + 1 < self.entry_count {
            self.selected += 1;
            let item_height = 20;
            let visible_items = 12;
            if self.selected >= self.scroll_offset + visible_items {
                self.scroll_offset = self.selected.saturating_sub(visible_items - 1);
            }
        }
    }

    fn enter(&mut self) {
        if self.selected >= self.entry_count {
            return;
        }

        let name = {
            let entry = &self.entries[self.selected];
            core::str::from_utf8(&entry.name[..entry.name_len as usize]).unwrap_or("").to_string()
        };

        if name == ".." {
            self.go_up();
            return;
        }

        let is_dir = {
            let entry = &self.entries[self.selected];
            entry.file_type == FileType::Directory
        };

        if is_dir {
            self.cd(&name);
        } else {
            self.open_file(&name);
        }
    }

    fn go_up(&mut self) {
        if self.cwd_len <= 1 {
            return;
        }

        let mut new_len = self.cwd_len;
        while new_len > 1 && self.cwd[new_len - 1] == b'/' {
            new_len -= 1;
        }
        while new_len > 1 && self.cwd[new_len - 1] != b'/' {
            new_len -= 1;
        }
        if new_len == 0 {
            new_len = 1;
        }
        self.cwd_len = new_len;
        self.refresh();
    }

    fn cd(&mut self, name: &str) {
        let new_path = if self.cwd_len == 1 {
            format!("/{}", name)
        } else {
            format!("{}/{}", core::str::from_utf8(&self.cwd[..self.cwd_len]).unwrap_or("/"), name)
        };

        if new_path.len() < MAX_PATH_LEN {
            self.cwd[..new_path.len()].copy_from_slice(new_path.as_bytes());
            self.cwd_len = new_path.len();
            self.refresh();
            self.set_status("DIRECTORY CHANGED");
        }
    }

    fn open_file(&mut self, name: &str) {
        self.set_status(&format!("OPENED: {}", name));
    }

    fn start_rename(&mut self) {
        if self.selected >= self.entry_count {
            return;
        }
        let entry = &self.entries[self.selected];
        let name = core::str::from_utf8(&entry.name[..entry.name_len as usize]).unwrap_or("");
        if name == ".." {
            return;
        }
        self.renaming = true;
        self.rename_index = self.selected;
        self.rename_len = entry.name_len as usize;
        self.rename_buffer[..self.rename_len].copy_from_slice(&entry.name[..self.rename_len]);
    }

    fn finish_rename(&mut self) {
        if !self.renaming || self.rename_index >= self.entry_count {
            return;
        }
        let old_name = core::str::from_utf8(&self.entries[self.rename_index].name[..self.entries[self.rename_index].name_len as usize]).unwrap_or("");
        let new_name = core::str::from_utf8(&self.rename_buffer[..self.rename_len]).unwrap_or("");
        
        if !new_name.is_empty() && new_name != old_name {
            let cwd_str = core::str::from_utf8(&self.cwd[..self.cwd_len]).unwrap_or("/");
            let old_path = format!("{}/{}", cwd_str.trim_end_matches('/'), old_name);
            let new_path = format!("{}/{}", cwd_str.trim_end_matches('/'), new_name);
            
            if self.vfs.rename(&old_path, &new_path).is_ok() {
                self.set_status("RENAMED");
                self.refresh();
            } else {
                self.set_status("RENAME FAILED");
            }
        }
        self.renaming = false;
        self.rename_len = 0;
        self.rename_buffer.fill(0);
    }

    fn cancel_rename(&mut self) {
        self.renaming = false;
        self.rename_len = 0;
        self.rename_buffer.fill(0);
    }

    fn delete_selected(&mut self) {
        if self.selected >= self.entry_count {
            return;
        }
        let entry = &self.entries[self.selected];
        let name = core::str::from_utf8(&entry.name[..entry.name_len as usize]).unwrap_or("");
        if name == ".." {
            return;
        }
        let cwd_str = core::str::from_utf8(&self.cwd[..self.cwd_len]).unwrap_or("/");
        let path = format!("{}/{}", cwd_str.trim_end_matches('/'), name);
        
        if self.vfs.remove(&path).is_ok() {
            self.set_status("DELETED");
            self.refresh();
        } else {
            self.set_status("DELETE FAILED");
        }
    }

    fn new_file(&mut self) {
        let cwd_str = core::str::from_utf8(&self.cwd[..self.cwd_len]).unwrap_or("/");
        let base_name = "NEWFILE";
        let mut name = String::from(base_name);
        let mut counter = 1;
        while self.vfs.stat(&format!("{}/{}", cwd_str.trim_end_matches('/'), name)).is_ok() {
            name = format!("{}{}", base_name, counter);
            counter += 1;
        }
        let path = format!("{}/{}", cwd_str.trim_end_matches('/'), name);
        if self.vfs.create(&path, FileType::Regular, 0o644).is_ok() {
            self.set_status("FILE CREATED");
            self.refresh();
        } else {
            self.set_status("CREATE FAILED");
        }
    }

    fn new_dir(&mut self) {
        let cwd_str = core::str::from_utf8(&self.cwd[..self.cwd_len]).unwrap_or("/");
        let base_name = "NEWDIR";
        let mut name = String::from(base_name);
        let mut counter = 1;
        while self.vfs.stat(&format!("{}/{}", cwd_str.trim_end_matches('/'), name)).is_ok() {
            name = format!("{}{}", base_name, counter);
            counter += 1;
        }
        let path = format!("{}/{}", cwd_str.trim_end_matches('/'), name);
        if self.vfs.mkdir(&path, 0o755).is_ok() {
            self.set_status("DIRECTORY CREATED");
            self.refresh();
        } else {
            self.set_status("CREATE FAILED");
        }
    }

    fn copy_selected(&mut self) {
        if self.selected >= self.entry_count {
            return;
        }
        let entry = &self.entries[self.selected];
        let name = core::str::from_utf8(&entry.name[..entry.name_len as usize]).unwrap_or("");
        if name == ".." {
            return;
        }
        self.set_status(&format!("COPIED: {}", name));
    }

    fn cut_selected(&mut self) {
        if self.selected >= self.entry_count {
            return;
        }
        let entry = &self.entries[self.selected];
        let name = core::str::from_utf8(&entry.name[..entry.name_len as usize]).unwrap_or("");
        if name == ".." {
            return;
        }
        self.set_status(&format!("CUT: {}", name));
    }

    fn paste(&mut self) {
        self.set_status("PASTE NOT IMPLEMENTED");
    }

    fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        self.refresh();
        self.set_status(if self.show_hidden { "SHOWING HIDDEN" } else { "HIDING HIDDEN" });
    }

    fn set_status(&mut self, msg: &str) {
        let bytes = msg.as_bytes();
        self.status_len = bytes.len().min(127);
        self.status_message[..self.status_len].copy_from_slice(&bytes[..self.status_len]);
        self.status_timer = 180;
    }
}

fn format_size(size: u64) -> String {
    if size < 1024 {
        format!("{}B", size)
    } else if size < 1024 * 1024 {
        format!("{:.1}K", size as f64 / 1024.0)
    } else if size < 1024 * 1024 * 1024 {
        format!("{:.1}M", size as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1}G", size as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}