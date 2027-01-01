use crate::nebula_fs::vfs::{self, EntryKind};
use crate::vga::{Color, ColorCode, ScreenChar};
use crate::window_manager::wm::Window;
use alloc::borrow::ToOwned;
use alloc::string::String;

const LIST_START: usize = 4;
const LIST_HEIGHT: usize = 9;

pub struct FileManagerState {
    path: String,
    scroll: usize,
    selected: Option<usize>,
}

impl FileManagerState {
    pub fn new() -> Self {
        Self {
            path: "/".to_owned(),
            scroll: 0,
            selected: None,
        }
    }

    pub fn create_window(&mut self) -> Window {
        let mut window = Window::new("File Manager".to_owned(), 5, 4, 66, 17);
        self.refresh(&mut window);
        window
    }

    pub fn refresh(&self, window: &mut Window) {
        for row in &mut window.contents {
            row.fill(ScreenChar::new(
                b' ',
                ColorCode::new(Color::White, Color::Black),
            ));
        }

        write_line(window, 2, 0, "FILES", Color::LightCyan, Color::Black);
        write_line(window, 2, 1, "<  Back", Color::White, Color::DarkGray);
        write_line(window, 12, 1, &self.path, Color::LightGray, Color::Black);
        write_line(
            window,
            2,
            2,
            "NAME                         TYPE       SIZE",
            Color::LightCyan,
            Color::Black,
        );
        horizontal_rule(window, 3);

        if !vfs::is_mounted() {
            write_line(
                window,
                3,
                5,
                "No storage volume is mounted.",
                Color::Yellow,
                Color::Black,
            );
            write_line(
                window,
                3,
                7,
                "Connect a disk to browse files.",
                Color::LightGray,
                Color::Black,
            );
            return;
        }

        let entries = match vfs::list(&self.path, "/") {
            Ok(entries) => entries,
            Err(_) => {
                write_line(
                    window,
                    3,
                    5,
                    "This folder is unavailable.",
                    Color::LightRed,
                    Color::Black,
                );
                return;
            }
        };
        if entries.is_empty() {
            write_line(
                window,
                3,
                5,
                "This folder is empty.",
                Color::LightGray,
                Color::Black,
            );
            return;
        }

        for (visible_index, entry) in entries
            .iter()
            .skip(self.scroll)
            .take(LIST_HEIGHT)
            .enumerate()
        {
            let row = LIST_START + visible_index;
            let is_selected = self.selected == Some(self.scroll + visible_index);
            let background = if is_selected {
                Color::Blue
            } else {
                Color::Black
            };
            let color = if is_selected {
                Color::White
            } else {
                Color::LightGray
            };
            fill_row(window, row, background);

            let is_directory = entry.kind == EntryKind::Directory;
            let marker = if is_directory { b'>' } else { b' ' };
            write_char(window, 2, row, marker, Color::LightCyan, background);
            write_line_limited(window, 4, row, &entry.name, 28, color, background);
            write_line(
                window,
                34,
                row,
                if is_directory { "Folder" } else { "File" },
                color,
                background,
            );
            if entry.kind == EntryKind::File {
                write_number(window, 45, row, entry.size as u32, color, background);
            } else {
                write_line(window, 45, row, "--", color, background);
            }
        }

        write_line(
            window,
            3,
            window.contents.len().saturating_sub(1),
            "Click folders | j/k + Enter",
            Color::Yellow,
            Color::Black,
        );
    }

    pub fn handle_click(&mut self, window: &mut Window, content_row: usize, column: usize) {
        if content_row == 1 && column < 10 {
            self.go_up();
            self.refresh(window);
            return;
        }
        if !(LIST_START..LIST_START + LIST_HEIGHT).contains(&content_row) {
            return;
        }

        let index = self.scroll + content_row - LIST_START;
        let Ok(entries) = vfs::list(&self.path, "/") else {
            return;
        };
        let Some(entry) = entries.get(index) else {
            return;
        };
        self.selected = Some(index);
        if entry.kind == EntryKind::Directory {
            self.enter(entry.name.clone());
        }
        self.refresh(window);
    }

    pub fn handle_key(&mut self, window: &mut Window, key: u8) {
        let Ok(entries) = vfs::list(&self.path, "/") else {
            if key == 0x1B {
                self.go_up();
            }
            self.refresh(window);
            return;
        };

        match key {
            b'k' | b'^' => {
                if let Some(selected) = self.selected {
                    self.selected = Some(selected.saturating_sub(1));
                    if self.selected.unwrap() < self.scroll {
                        self.scroll = self.selected.unwrap();
                    }
                } else if self.scroll > 0 {
                    self.scroll -= 1;
                }
            }
            b'j' | b'v' => {
                let selected = self
                    .selected
                    .map_or(0, |selected| selected.saturating_add(1));
                if selected < entries.len() {
                    self.selected = Some(selected);
                    if selected >= self.scroll + LIST_HEIGHT {
                        self.scroll = selected + 1 - LIST_HEIGHT;
                    }
                }
            }
            b'\n' => {
                if let Some(entry) = self.selected.and_then(|index| entries.get(index)) {
                    if entry.kind == EntryKind::Directory {
                        self.enter(entry.name.clone());
                    }
                }
            }
            0x1B | b'[' => self.go_up(),
            _ => {}
        }
        self.refresh(window);
    }

    fn enter(&mut self, name: String) {
        if self.path == "/" {
            self.path.push_str(&name);
        } else {
            self.path.push('/');
            self.path.push_str(&name);
        }
        self.selected = None;
        self.scroll = 0;
    }

    fn go_up(&mut self) {
        if self.path != "/" {
            if let Some(separator) = self.path.rfind('/') {
                if separator == 0 {
                    self.path.truncate(1);
                } else {
                    self.path.truncate(separator);
                }
            } else {
                self.path = "/".to_owned();
            }
            self.selected = None;
            self.scroll = 0;
        }
    }
}

fn fill_row(window: &mut Window, row: usize, background: Color) {
    if let Some(line) = window.contents.get_mut(row) {
        line.fill(ScreenChar::new(
            b' ',
            ColorCode::new(Color::White, background),
        ));
    }
}

fn horizontal_rule(window: &mut Window, row: usize) {
    for column in 2..window.width.saturating_sub(2) {
        write_char(window, column, row, b'-', Color::DarkGray, Color::Black);
    }
}

fn write_char(
    window: &mut Window,
    column: usize,
    row: usize,
    character: u8,
    foreground: Color,
    background: Color,
) {
    if let Some(cell) = window
        .contents
        .get_mut(row)
        .and_then(|line| line.get_mut(column))
    {
        *cell = ScreenChar::new(character, ColorCode::new(foreground, background));
    }
}

fn write_line(
    window: &mut Window,
    column: usize,
    row: usize,
    text: &str,
    foreground: Color,
    background: Color,
) {
    write_line_limited(
        window,
        column,
        row,
        text,
        usize::MAX,
        foreground,
        background,
    );
}

fn write_line_limited(
    window: &mut Window,
    column: usize,
    row: usize,
    text: &str,
    limit: usize,
    foreground: Color,
    background: Color,
) {
    for (offset, character) in text.bytes().take(limit).enumerate() {
        write_char(
            window,
            column + offset,
            row,
            character,
            foreground,
            background,
        );
    }
}

fn write_number(
    window: &mut Window,
    column: usize,
    row: usize,
    value: u32,
    foreground: Color,
    background: Color,
) {
    let mut digits = [0u8; 10];
    let mut value = value;
    let mut count = 0;
    loop {
        digits[count] = b'0' + (value % 10) as u8;
        count += 1;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    for (offset, digit) in digits[..count].iter().rev().enumerate() {
        write_char(window, column + offset, row, *digit, foreground, background);
    }
}
