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
use crate::kernel::vfs::{Vfs, VfsError, FileType};
use alloc::format;
use alloc::vec::Vec;
use alloc::string::ToString;

const HISTORY_LINES: usize = 32;
const LINE_CAPACITY: usize = 80;
const INPUT_CAPACITY: usize = 128;

pub struct TerminalApp {
    lines: [[u8; LINE_CAPACITY]; HISTORY_LINES],
    lengths: [u8; HISTORY_LINES],
    line_count: usize,
    input: [u8; INPUT_CAPACITY],
    input_len: usize,
    cwd: [u8; 256],
    cwd_len: usize,
    vfs: Vfs,
}

impl TerminalApp {
    pub fn new() -> Self {
        let mut app = Self {
            lines: [[0; LINE_CAPACITY]; HISTORY_LINES],
            lengths: [0; HISTORY_LINES],
            line_count: 0,
            input: [0; INPUT_CAPACITY],
            input_len: 0,
            cwd: [0; 256],
            cwd_len: 1,
            vfs: Vfs::new(),
        };
        app.cwd[0] = b'/';
        app.push_line(b"NEBULAOS TERMINAL v0.1.0");
        app.push_line(b"TYPE HELP FOR COMMANDS");
        app.push_line(b"");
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
        self.execute_command(&command[..length]);
    }

    fn execute_command(&mut self, cmd: &[u8]) {
        let parts: Vec<&[u8]> = cmd.split(|b| *b == b' ').filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            return;
        }

        match parts[0] {
            b"HELP" => self.cmd_help(),
            b"VERSION" => self.push_line(b"NEBULAOS V0.0.1-DEV1"),
            b"CLEAR" => self.cmd_clear(),
            b"LS" => self.cmd_ls(&parts[1..]),
            b"CD" => self.cmd_cd(&parts[1..]),
            b"PWD" => self.cmd_pwd(),
            b"CAT" => self.cmd_cat(&parts[1..]),
            b"MKDIR" => self.cmd_mkdir(&parts[1..]),
            b"TOUCH" => self.cmd_touch(&parts[1..]),
            b"RM" => self.cmd_rm(&parts[1..]),
            b"RMDIR" => self.cmd_rmdir(&parts[1..]),
            b"MV" => self.cmd_mv(&parts[1..]),
            b"CP" => self.cmd_cp(&parts[1..]),
            b"FIND" => self.cmd_find(&parts[1..]),
            b"STAT" => self.cmd_stat(&parts[1..]),
            b"ECHO" => self.cmd_echo(&parts[1..]),
            _ => self.push_line(b"COMMAND NOT FOUND - TYPE HELP"),
        }
    }

    fn cmd_help(&mut self) {
        self.push_line(b"FILESYSTEM COMMANDS:");
        self.push_line(b"  LS [path]       - List directory contents");
        self.push_line(b"  CD [path]       - Change directory");
        self.push_line(b"  PWD             - Print working directory");
        self.push_line(b"  CAT <file>      - Display file contents");
        self.push_line(b"  MKDIR <path>    - Create directory");
        self.push_line(b"  TOUCH <file>    - Create empty file");
        self.push_line(b"  RM <file>       - Remove file");
        self.push_line(b"  RMDIR <dir>     - Remove empty directory");
        self.push_line(b"  MV <src> <dst>  - Move/rename file");
        self.push_line(b"  CP <src> <dst>  - Copy file");
        self.push_line(b"  FIND <name>     - Find file by name");
        self.push_line(b"  STAT <file>     - Show file info");
        self.push_line(b"  ECHO <text>     - Print text");
        self.push_line(b"");
        self.push_line(b"SYSTEM COMMANDS:");
        self.push_line(b"  HELP            - Show this help");
        self.push_line(b"  VERSION         - Show version");
        self.push_line(b"  CLEAR           - Clear screen");
    }

    fn cmd_clear(&mut self) {
        self.lines = [[0; LINE_CAPACITY]; HISTORY_LINES];
        self.lengths = [0; HISTORY_LINES];
        self.line_count = 0;
    }

    fn cmd_pwd(&mut self) {
        let cwd_str = core::str::from_utf8(&self.cwd[..self.cwd_len]).unwrap_or("/");
        let cwd_bytes = cwd_str.as_bytes();
        let mut buf = [0u8; LINE_CAPACITY];
        let len = cwd_bytes.len().min(LINE_CAPACITY);
        buf[..len].copy_from_slice(&cwd_bytes[..len]);
        self.push_line(&buf[..len]);
    }

    fn resolve_path(&self, path: &[u8]) -> [u8; 256] {
        let mut result = [0u8; 256];
        let mut len = 0;

        if path.is_empty() {
            result[..self.cwd_len].copy_from_slice(&self.cwd[..self.cwd_len]);
            return result;
        }

        if path[0] == b'/' {
            len = path.len().min(255);
            result[..len].copy_from_slice(&path[..len]);
        } else {
            result[..self.cwd_len].copy_from_slice(&self.cwd[..self.cwd_len]);
            len = self.cwd_len;
            if len > 0 && result[len - 1] != b'/' {
                if len < 255 {
                    result[len] = b'/';
                    len += 1;
                }
            }
            let add_len = path.len().min(255 - len);
            result[len..len + add_len].copy_from_slice(&path[..add_len]);
            len += add_len;
        }

        let normalized = normalize_path_bytes(&result[..len]);
        let mut final_result = [0u8; 256];
        let nlen = normalized.len().min(255);
        final_result[..nlen].copy_from_slice(&normalized[..nlen]);
        final_result
    }

    fn cmd_ls(&mut self, args: &[&[u8]]) {
        let path_buf;
        let path = if args.is_empty() {
            &self.cwd[..self.cwd_len]
        } else {
            path_buf = self.resolve_path(args[0]);
            &path_buf[..]
        };

        let path_str = core::str::from_utf8(&path[..path.iter().position(|&b| b == 0).unwrap_or(path.len())]).unwrap_or("/");
        
        match self.vfs.readdir(path_str) {
            Ok(entries) => {
                if entries.is_empty() {
                    self.push_line(b"(empty)");
                } else {
                    for entry in entries {
                        let type_char = match entry.file_type {
                            FileType::Directory => b'd',
                            FileType::Regular => b'-',
                            FileType::Symlink => b'l',
                            _ => b'?',
                        };
                        let mut line = [0u8; LINE_CAPACITY];
                        line[0] = type_char;
                        line[1] = b' ';
                        let name_bytes = entry.name.as_bytes();
                        let copy_len = name_bytes.len().min(LINE_CAPACITY - 2);
                        line[2..2 + copy_len].copy_from_slice(&name_bytes[..copy_len]);
                        self.push_line(&line[..2 + copy_len]);
                    }
                }
            }
            Err(e) => self.push_line(format!("LS ERROR: {}", e).as_bytes()),
        }
    }

    fn cmd_cd(&mut self, args: &[&[u8]]) {
        let path_buf;
        let path = if args.is_empty() {
            b"/"
        } else {
            path_buf = self.resolve_path(args[0]);
            &path_buf[..]
        };

        let path_str = core::str::from_utf8(&path[..path.iter().position(|&b| b == 0).unwrap_or(path.len())]).unwrap_or("/");
        
        match self.vfs.stat(path_str) {
            Ok(stat) => {
                if stat.file_type == FileType::Directory {
                    let len = path.iter().position(|&b| b == 0).unwrap_or(path.len());
                    self.cwd[..len].copy_from_slice(&path[..len]);
                    self.cwd_len = len;
                    self.push_line(b"OK");
                } else {
                    self.push_line(b"NOT A DIRECTORY");
                }
            }
            Err(e) => self.push_line(format!("CD ERROR: {}", e).as_bytes()),
        }
    }

    fn cmd_cat(&mut self, args: &[&[u8]]) {
        if args.is_empty() {
            self.push_line(b"USAGE: CAT <file>");
            return;
        }

        let path = self.resolve_path(args[0]);
        let path_str = core::str::from_utf8(&path[..path.iter().position(|&b| b == 0).unwrap_or(path.len())]).unwrap_or("/");
        
        match self.vfs.stat(path_str) {
            Ok(stat) => {
                if stat.file_type != FileType::Regular {
                    self.push_line(b"NOT A REGULAR FILE");
                    return;
                }
            }
            Err(e) => {
                self.push_line(format!("CAT ERROR: {}", e).as_bytes());
                return;
            }
        }

        let mut file = match self.vfs.open(path_str, 0) {
            Ok(f) => f,
            Err(e) => {
                self.push_line(format!("OPEN ERROR: {}", e).as_bytes());
                return;
            }
        };

        let mut buffer = [0u8; 512];
        loop {
            match file.read(&self.vfs, &mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    self.push_line(&buffer[..n]);
                }
                Err(e) => {
                    self.push_line(format!("READ ERROR: {}", e).as_bytes());
                    break;
                }
            }
        }
    }

    fn cmd_mkdir(&mut self, args: &[&[u8]]) {
        if args.is_empty() {
            self.push_line(b"USAGE: MKDIR <path>");
            return;
        }

        let path = self.resolve_path(args[0]);
        let path_str = core::str::from_utf8(&path[..path.iter().position(|&b| b == 0).unwrap_or(path.len())]).unwrap_or("/");
        
        match self.vfs.mkdir(path_str, 0o755) {
            Ok(_) => self.push_line(b"DIRECTORY CREATED"),
            Err(e) => self.push_line(format!("MKDIR ERROR: {}", e).as_bytes()),
        }
    }

    fn cmd_touch(&mut self, args: &[&[u8]]) {
        if args.is_empty() {
            self.push_line(b"USAGE: TOUCH <file>");
            return;
        }

        let path = self.resolve_path(args[0]);
        let path_str = core::str::from_utf8(&path[..path.iter().position(|&b| b == 0).unwrap_or(path.len())]).unwrap_or("/");
        
        match self.vfs.create(path_str, FileType::Regular, 0o644) {
            Ok(_) => self.push_line(b"FILE CREATED"),
            Err(e) => self.push_line(format!("TOUCH ERROR: {}", e).as_bytes()),
        }
    }

    fn cmd_rm(&mut self, args: &[&[u8]]) {
        if args.is_empty() {
            self.push_line(b"USAGE: RM <file>");
            return;
        }

        let path = self.resolve_path(args[0]);
        let path_str = core::str::from_utf8(&path[..path.iter().position(|&b| b == 0).unwrap_or(path.len())]).unwrap_or("/");
        
        match self.vfs.remove(path_str) {
            Ok(_) => self.push_line(b"FILE REMOVED"),
            Err(e) => self.push_line(format!("RM ERROR: {}", e).as_bytes()),
        }
    }

    fn cmd_rmdir(&mut self, args: &[&[u8]]) {
        if args.is_empty() {
            self.push_line(b"USAGE: RMDIR <dir>");
            return;
        }

        let path = self.resolve_path(args[0]);
        let path_str = core::str::from_utf8(&path[..path.iter().position(|&b| b == 0).unwrap_or(path.len())]).unwrap_or("/");
        
        match self.vfs.remove(path_str) {
            Ok(_) => self.push_line(b"DIRECTORY REMOVED"),
            Err(e) => self.push_line(format!("RMDIR ERROR: {}", e).as_bytes()),
        }
    }

    fn cmd_mv(&mut self, args: &[&[u8]]) {
        if args.len() < 2 {
            self.push_line(b"USAGE: MV <src> <dst>");
            return;
        }

        let src = self.resolve_path(args[0]);
        let dst = self.resolve_path(args[1]);
        let src_str = core::str::from_utf8(&src[..src.iter().position(|&b| b == 0).unwrap_or(src.len())]).unwrap_or("/");
        let dst_str = core::str::from_utf8(&dst[..dst.iter().position(|&b| b == 0).unwrap_or(dst.len())]).unwrap_or("/");
        
        match self.vfs.rename(src_str, dst_str) {
            Ok(_) => self.push_line(b"MOVED"),
            Err(e) => self.push_line(format!("MV ERROR: {}", e).as_bytes()),
        }
    }

    fn cmd_cp(&mut self, args: &[&[u8]]) {
        if args.len() < 2 {
            self.push_line(b"USAGE: CP <src> <dst>");
            return;
        }

        let src = self.resolve_path(args[0]);
        let dst = self.resolve_path(args[1]);
        let src_str = core::str::from_utf8(&src[..src.iter().position(|&b| b == 0).unwrap_or(src.len())]).unwrap_or("/");
        let dst_str = core::str::from_utf8(&dst[..dst.iter().position(|&b| b == 0).unwrap_or(dst.len())]).unwrap_or("/");
        
        let mut src_file = match self.vfs.open(src_str, 0) {
            Ok(f) => f,
            Err(e) => {
                self.push_line(format!("OPEN SRC ERROR: {}", e).as_bytes());
                return;
            }
        };

        match self.vfs.create(dst_str, FileType::Regular, 0o644) {
            Ok(_) => {}
            Err(e) => {
                self.push_line(format!("CREATE DST ERROR: {}", e).as_bytes());
                return;
            }
        }

        let mut dst_file = match self.vfs.open(dst_str, 0) {
            Ok(f) => f,
            Err(e) => {
                self.push_line(format!("OPEN DST ERROR: {}", e).as_bytes());
                return;
            }
        };

        let mut buffer = [0u8; 512];
        loop {
            match src_file.read(&self.vfs, &mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    if let Err(e) = dst_file.write(&mut self.vfs, &buffer[..n]) {
                        self.push_line(format!("WRITE ERROR: {}", e).as_bytes());
                        return;
                    }
                }
                Err(e) => {
                    self.push_line(format!("READ ERROR: {}", e).as_bytes());
                    return;
                }
            }
        }
        self.push_line(b"COPIED");
    }

    fn cmd_find(&mut self, args: &[&[u8]]) {
        if args.is_empty() {
            self.push_line(b"USAGE: FIND <name>");
            return;
        }

        let name = core::str::from_utf8(args[0]).unwrap_or("");
        let cwd_str = core::str::from_utf8(&self.cwd[..self.cwd_len]).unwrap_or("/").to_string();
        
        self.find_recursive(&cwd_str, name, 0);
    }

    fn find_recursive(&mut self, path: &str, name: &str, depth: usize) {
        if depth > 10 {
            return;
        }

        match self.vfs.readdir(path) {
            Ok(entries) => {
                for entry in entries {
                    if entry.name.contains(name) {
                        let full_path = if path == "/" {
                            format!("/{}", entry.name)
                        } else {
                            format!("{}/{}", path, entry.name)
                        };
                        self.push_line(full_path.as_bytes());
                    }
                    if entry.file_type == FileType::Directory && entry.name != "." && entry.name != ".." {
                        let full_path = if path == "/" {
                            format!("/{}", entry.name)
                        } else {
                            format!("{}/{}", path, entry.name)
                        };
                        self.find_recursive(&full_path, name, depth + 1);
                    }
                }
            }
            Err(_) => {}
        }
    }

    fn cmd_stat(&mut self, args: &[&[u8]]) {
        if args.is_empty() {
            self.push_line(b"USAGE: STAT <file>");
            return;
        }

        let path = self.resolve_path(args[0]);
        let path_str = core::str::from_utf8(&path[..path.iter().position(|&b| b == 0).unwrap_or(path.len())]).unwrap_or("/");
        
        match self.vfs.stat(path_str) {
            Ok(stat) => {
                let type_str = match stat.file_type {
                    FileType::Directory => "DIR",
                    FileType::Regular => "FILE",
                    FileType::Symlink => "LINK",
                    _ => "OTHER",
                };
                self.push_line(format!("TYPE: {}", type_str).as_bytes());
                self.push_line(format!("SIZE: {} bytes", stat.size).as_bytes());
                self.push_line(format!("INODE: {}", stat.inode).as_bytes());
                self.push_line(format!("MODE: {:o}", stat.mode).as_bytes());
            }
            Err(e) => self.push_line(format!("STAT ERROR: {}", e).as_bytes()),
        }
    }

    fn cmd_echo(&mut self, args: &[&[u8]]) {
        for (i, arg) in args.iter().enumerate() {
            if i > 0 {
                self.push_line(b" ");
            }
            self.push_line(arg);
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

fn normalize_path_bytes(path: &[u8]) -> alloc::vec::Vec<u8> {
    if path.is_empty() {
        return alloc::vec![b'/'];
    }
    let mut parts = alloc::vec::Vec::new();
    let mut current = alloc::vec::Vec::new();
    for &b in path {
        if b == b'/' {
            if !current.is_empty() {
                let part = alloc::str::from_utf8(&current).unwrap_or("");
                match part {
                    "." => {}
                    ".." => {
                        if !parts.is_empty() {
                            parts.pop();
                        }
                    }
                    _ => parts.push(current.clone()),
                }
                current.clear();
            }
        } else {
            current.push(b);
        }
    }
    if !current.is_empty() {
        let part = alloc::str::from_utf8(&current).unwrap_or("");
        match part {
            "." => {}
            ".." => {
                if !parts.is_empty() {
                    parts.pop();
                }
            }
            _ => parts.push(current),
        }
    }
    if parts.is_empty() {
        alloc::vec![b'/']
    } else {
        let mut result = alloc::vec![b'/'];
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                result.push(b'/');
            }
            result.extend_from_slice(part);
        }
        result
    }
}

fn equals(left: &[u8], right: &[u8]) -> bool {
    left.eq_ignore_ascii_case(right)
}