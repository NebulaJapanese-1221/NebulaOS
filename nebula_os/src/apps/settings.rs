use crate::vga::{Color, ColorCode, ScreenChar};
use crate::window_manager::wm::Window;
use alloc::borrow::ToOwned;

pub const SIDEBAR_WIDTH: usize = 16;
const CONTENT_START: usize = SIDEBAR_WIDTH + 1;
pub const VIEWPORT_START: usize = 2;
const CATEGORY_START: usize = 3;
const CATEGORY_SPACING: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsCategory {
    Overview,
    Display,
    Input,
    About,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingAction {
    ToggleWallpaper,
    ToggleCursor,
}

const CATEGORIES: [(SettingsCategory, &str); 4] = [
    (SettingsCategory::Overview, "Overview"),
    (SettingsCategory::Display, "Display"),
    (SettingsCategory::Input, "Input"),
    (SettingsCategory::About, "About"),
];

pub fn create_window() -> Window {
    let mut window = Window::new("Settings".to_owned(), 5, 0, 60, 20);
    refresh(&mut window, false, true, SettingsCategory::Overview, 0);
    window
}

pub fn refresh(
    window: &mut Window,
    aurora_wallpaper: bool,
    cursor_visible: bool,
    category: SettingsCategory,
    scroll: usize,
) {
    for row in &mut window.contents {
        row.fill(ScreenChar::new(
            b' ',
            ColorCode::new(Color::White, Color::Black),
        ));
    }

    draw_sidebar(window, category);
    let viewport_rows = viewport_rows(window);
    let scroll = scroll.min(max_scroll(window, category));
    let content_width = window.width.saturating_sub(CONTENT_START + 2);

    write_line(
        window,
        CONTENT_START,
        0,
        content_width,
        category_title(category),
        Color::LightCyan,
    );
    write_line(
        window,
        CONTENT_START,
        1,
        content_width,
        "----------------------------------------",
        Color::DarkGray,
    );

    for visible_row in 0..viewport_rows {
        let content_index = scroll + visible_row;
        if content_index >= content_count(category) {
            break;
        }
        let (text, color) = content_line(category, content_index, aurora_wallpaper, cursor_visible);
        write_line(
            window,
            CONTENT_START,
            VIEWPORT_START + visible_row,
            content_width,
            text,
            color,
        );
    }

    draw_scrollbar(window, category, scroll);
    if let Some(last_row) = window.contents.len().checked_sub(1) {
        write_line(
            window,
            CONTENT_START,
            last_row,
            content_width,
            "Arrows scroll  [ ] categories",
            Color::Yellow,
        );
    }
    window.current_line = 0;
    window.cursor_pos = 0;
}

pub fn category_for_sidebar_row(row: usize) -> Option<SettingsCategory> {
    let index = row
        .checked_sub(CATEGORY_START)?
        .checked_div(CATEGORY_SPACING)?;
    let category = CATEGORIES.get(index)?.0;
    let category_row = CATEGORY_START + index * CATEGORY_SPACING;
    (row < category_row + 2).then_some(category)
}

pub fn next_category(category: SettingsCategory, direction: isize) -> SettingsCategory {
    let current = CATEGORIES
        .iter()
        .position(|(candidate, _)| *candidate == category)
        .unwrap_or(0) as isize;
    let next = (current + direction).rem_euclid(CATEGORIES.len() as isize) as usize;
    CATEGORIES[next].0
}

pub fn setting_for_content_row(
    category: SettingsCategory,
    scroll: usize,
    visible_row: usize,
) -> Option<SettingAction> {
    let index = scroll.checked_add(visible_row)?;
    match (category, index) {
        (SettingsCategory::Display, 0) => Some(SettingAction::ToggleWallpaper),
        (SettingsCategory::Display, 1) => Some(SettingAction::ToggleCursor),
        _ => None,
    }
}

pub fn max_scroll(window: &Window, category: SettingsCategory) -> usize {
    max_scroll_for_count(content_count(category), viewport_rows(window))
}

pub fn is_scrollbar_row(window: &Window, row: usize) -> bool {
    (VIEWPORT_START..VIEWPORT_START + viewport_rows(window)).contains(&row)
}

pub fn scroll_from_track_row(
    window: &Window,
    category: SettingsCategory,
    clicked_row: usize,
) -> usize {
    scroll_for_track_row(
        max_scroll(window, category),
        viewport_rows(window),
        clicked_row,
    )
}

fn max_scroll_for_count(content_rows: usize, viewport_rows: usize) -> usize {
    content_rows.saturating_sub(viewport_rows)
}

fn scroll_for_track_row(max_scroll: usize, track_len: usize, clicked_row: usize) -> usize {
    if max_scroll == 0 || track_len == 0 {
        return 0;
    }

    let content_rows = max_scroll + track_len;
    let thumb_len = (track_len * track_len / content_rows).max(1);
    let thumb_travel = track_len.saturating_sub(thumb_len);
    if thumb_travel == 0 {
        return 0;
    }
    let clicked_offset = clicked_row
        .saturating_sub(VIEWPORT_START)
        .min(track_len - 1);
    let thumb_top = clicked_offset
        .saturating_sub(thumb_len / 2)
        .min(thumb_travel);
    (thumb_top * max_scroll + thumb_travel / 2) / thumb_travel
}

fn viewport_rows(window: &Window) -> usize {
    window.contents.len().saturating_sub(VIEWPORT_START + 1)
}

fn draw_sidebar(window: &mut Window, selected: SettingsCategory) {
    for (row_index, row) in window.contents.iter_mut().enumerate() {
        for cell in row.iter_mut().take(SIDEBAR_WIDTH) {
            *cell = ScreenChar::new(b' ', ColorCode::new(Color::White, Color::DarkGray));
        }
        if row_index == 0 {
            for (column, character) in b"SETTINGS".iter().enumerate() {
                row[column + 2] = ScreenChar::new(
                    *character,
                    ColorCode::new(Color::LightCyan, Color::DarkGray),
                );
            }
        }
        if row_index == 1 {
            for column in 0..SIDEBAR_WIDTH {
                row[column] =
                    ScreenChar::new(b'-', ColorCode::new(Color::LightGray, Color::DarkGray));
            }
        }
    }

    for (index, (category, label)) in CATEGORIES.iter().enumerate() {
        let row_index = CATEGORY_START + index * CATEGORY_SPACING;
        let Some(row) = window.contents.get_mut(row_index) else {
            continue;
        };
        let background = if *category == selected {
            Color::Blue
        } else {
            Color::DarkGray
        };
        for column in 1..SIDEBAR_WIDTH - 1 {
            row[column] = ScreenChar::new(b' ', ColorCode::new(Color::White, background));
        }
        for (offset, character) in label.bytes().take(SIDEBAR_WIDTH - 2).enumerate() {
            row[offset + 1] = ScreenChar::new(character, ColorCode::new(Color::White, background));
        }
    }

    for row in &mut window.contents {
        row[SIDEBAR_WIDTH] = ScreenChar::new(b'|', ColorCode::new(Color::DarkGray, Color::Black));
    }
}

fn draw_scrollbar(window: &mut Window, category: SettingsCategory, scroll: usize) {
    let max_scroll = max_scroll(window, category);
    let track_len = viewport_rows(window);
    if max_scroll == 0 || track_len == 0 {
        return;
    }
    let column = window.width.saturating_sub(2);
    let thumb_len = (track_len * track_len / content_count(category)).max(1);
    let thumb_travel = track_len.saturating_sub(thumb_len);
    let thumb_top = if max_scroll == 0 {
        0
    } else {
        scroll.min(max_scroll) * thumb_travel / max_scroll
    };
    for offset in 0..track_len {
        let row = VIEWPORT_START + offset;
        if row >= window.contents.len() || column >= window.width {
            break;
        }
        let is_thumb = (thumb_top..thumb_top + thumb_len).contains(&offset);
        window.contents[row][column] = ScreenChar::new(
            if is_thumb { b'#' } else { b'|' },
            ColorCode::new(
                if is_thumb {
                    Color::White
                } else {
                    Color::LightGray
                },
                if is_thumb {
                    Color::Blue
                } else {
                    Color::DarkGray
                },
            ),
        );
    }
}

fn category_title(category: SettingsCategory) -> &'static str {
    match category {
        SettingsCategory::Overview => "System overview",
        SettingsCategory::Display => "Display settings",
        SettingsCategory::Input => "Input settings",
        SettingsCategory::About => "About NebulaOS",
    }
}

fn content_count(category: SettingsCategory) -> usize {
    match category {
        SettingsCategory::Overview => 8,
        SettingsCategory::Display => 20,
        SettingsCategory::Input => 8,
        SettingsCategory::About => 12,
    }
}

fn content_line(
    category: SettingsCategory,
    index: usize,
    aurora_wallpaper: bool,
    cursor_visible: bool,
) -> (&'static str, Color) {
    match category {
        SettingsCategory::Overview => match index {
            0 => ("Personalize the desktop and input.", Color::White),
            1 => ("Choose a category on the left.", Color::White),
            2 => ("Display options apply immediately.", Color::LightGray),
            3 => ("GRUB selects the framebuffer mode.", Color::LightGray),
            4 => ("Rendering uses a RAM back buffer.", Color::LightGray),
            5 => ("Input devices: PS/2 mouse/keyboard.", Color::LightGray),
            6 => ("Use the arrow keys to scroll.", Color::Yellow),
            _ => ("Use [ and ] to change categories.", Color::Yellow),
        },
        SettingsCategory::Display => match index {
            0 => (
                if aurora_wallpaper {
                    "Wallpaper: Aurora (press 1 to change)"
                } else {
                    "Wallpaper: Nebula (press 1 to change)"
                },
                Color::White,
            ),
            1 => (
                if cursor_visible {
                    "Mouse pointer: Visible (press 2)"
                } else {
                    "Mouse pointer: Hidden (press 2)"
                },
                Color::White,
            ),
            2 => ("Framebuffer: RGB, selected by GRUB", Color::LightGray),
            3 => ("Pixel formats: 24-bit and 32-bit", Color::LightGray),
            4 => ("Renderer: double buffered", Color::LightGray),
            5 => ("Cursor: software-rendered", Color::LightGray),
            6 => ("Desktop icons use generated artwork.", Color::LightGray),
            7 => ("Wallpaper preference is session-only.", Color::LightGray),
            8 => ("", Color::LightGray),
            9 => ("Display details", Color::LightCyan),
            10 => ("Resolution follows GRUB's mode.", Color::LightGray),
            11 => ("Back buffer is copied once per frame.", Color::LightGray),
            12 => ("No triple buffering is enabled.", Color::LightGray),
            13 => ("Colors use the framebuffer RGB masks.", Color::LightGray),
            14 => ("Window layout uses a text-cell grid.", Color::LightGray),
            15 => ("", Color::LightGray),
            16 => ("Controls", Color::LightCyan),
            17 => ("Select the first two rows to toggle.", Color::LightGray),
            18 => ("Pointer visibility can be toggled here.", Color::LightGray),
            _ => ("Scroll to review all display details.", Color::LightGray),
        },
        SettingsCategory::Input => match index {
            0 => ("Keyboard: PS/2 set 1 scancodes", Color::White),
            1 => ("Mouse: PS/2 three-byte packets", Color::White),
            2 => ("Input queue: bounded, 128 bytes", Color::LightGray),
            3 => ("Queue overflow is reported on serial.", Color::LightGray),
            4 => ("F1 opens or closes the Start menu.", Color::LightGray),
            5 => ("Tab cycles focus between windows.", Color::LightGray),
            6 => ("Arrow keys navigate the desktop.", Color::LightGray),
            _ => ("Mouse state is read with IRQs disabled.", Color::LightGray),
        },
        SettingsCategory::About => match index {
            0 => ("Version: 0.0.1", Color::White),
            1 => ("Project: NebulaOS", Color::White),
            2 => ("Kernel language: Rust", Color::LightGray),
            3 => ("Architecture: x86_64", Color::LightGray),
            4 => ("Boot protocol: GRUB / Multiboot2", Color::LightGray),
            5 => ("Desktop: RGB framebuffer GUI", Color::LightGray),
            6 => ("Filesystem: NebulaFS", Color::LightGray),
            7 => ("License: GPL-3.0-only", Color::LightGray),
            8 => ("Created by NebulaJapanese-1221", Color::LightGray),
            9 => ("Thanks to Phil Opp's OS tutorial.", Color::LightGray),
            10 => ("Fork of ParvaOS by Francesco Giannice", Color::LightGray),
            _ => ("Core code is under active development.", Color::Yellow),
        },
    }
}

fn write_line(
    window: &mut Window,
    start_column: usize,
    row: usize,
    width: usize,
    text: &str,
    foreground: Color,
) {
    if row >= window.contents.len() || start_column >= window.width {
        return;
    }
    let end_column = start_column.saturating_add(width).min(window.width);
    for (column, character) in text
        .bytes()
        .take(end_column.saturating_sub(start_column))
        .enumerate()
    {
        window.contents[row][start_column + column] =
            ScreenChar::new(character, ColorCode::new(foreground, Color::Black));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_navigates_all_categories_including_about() {
        assert_eq!(
            category_for_sidebar_row(3),
            Some(SettingsCategory::Overview)
        );
        assert_eq!(category_for_sidebar_row(6), Some(SettingsCategory::Display));
        assert_eq!(category_for_sidebar_row(9), Some(SettingsCategory::Input));
        assert_eq!(category_for_sidebar_row(12), Some(SettingsCategory::About));
        assert_eq!(
            next_category(SettingsCategory::Input, 1),
            SettingsCategory::About
        );
    }

    #[test]
    fn display_page_scrollbar_reaches_both_ends_and_actions_remain_addressable() {
        let viewport_rows = 16;
        let maximum = max_scroll_for_count(content_count(SettingsCategory::Display), viewport_rows);
        assert!(maximum > 0);
        assert_eq!(
            scroll_for_track_row(maximum, viewport_rows, VIEWPORT_START),
            0
        );
        assert_eq!(
            scroll_for_track_row(maximum, viewport_rows, VIEWPORT_START + viewport_rows - 1),
            maximum
        );
        assert_eq!(
            setting_for_content_row(SettingsCategory::Display, 0, 0),
            Some(SettingAction::ToggleWallpaper)
        );
    }
}
