use crate::apps::settings::{self, SettingAction, SettingsCategory};
use crate::graphics::{AppIcon, Framebuffer};
use crate::mouse::{self, MouseSnapshot};
use crate::{
    interrupts::INPUT_QUEUE,
    nebula_fs::zfs::{Dir, File},
    vga::{Color, ColorCode, ScreenChar, BUFFER_HEIGHT, BUFFER_WIDTH},
};
use alloc::{string::String, vec::Vec};
use x86_64::instructions::hlt;

const DESKTOP_BG: Color = Color::LightBlue;

type Buffer2D = [[ScreenChar; BUFFER_WIDTH]; BUFFER_HEIGHT];

pub struct Window {
    pub contents: Vec<Vec<ScreenChar>>,
    pub name: String,
    pub x_pos: usize,
    pub y_pos: usize,
    pub width: usize,
    pub height: usize,
    pub is_minimized: bool,
    pub is_open: bool,
    pub input_buffer: String,
    pub command_history: Vec<String>,
    pub current_line: usize,
    pub cursor_pos: usize,
    pub needs_redraw: bool,
    pub move_mode: bool,
    pub is_fullscreen: bool,
    pub original_x: usize,
    pub original_y: usize,
    pub original_width: usize,
    pub original_height: usize,
    pub needs_desktop_redraw: bool,
}

impl Window {
    pub fn new(name: String, x_pos: usize, y_pos: usize, width: usize, height: usize) -> Self {
        let width = width.clamp(4, BUFFER_WIDTH);
        let height = height.clamp(2, BUFFER_HEIGHT - 1);
        let x_pos = x_pos.min(BUFFER_WIDTH - width);
        let y_pos = y_pos.min(BUFFER_HEIGHT - height - 1);
        let mut contents = alloc::vec![
            alloc::vec![ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Black)); width];
            height - 1
        ];

        // Add initial prompt
        let prompt = b"> ";
        for (i, &ch) in prompt.iter().enumerate() {
            contents[0][i] = ScreenChar::new(ch, ColorCode::new(Color::White, Color::Black));
        }

        Self {
            contents,
            name,
            x_pos,
            y_pos,
            width,
            height,
            is_minimized: false,
            is_open: true,
            input_buffer: String::new(),
            command_history: Vec::new(),
            current_line: 0,
            cursor_pos: 2, // Start after "> "
            needs_redraw: true,
            move_mode: false,
            is_fullscreen: false,
            original_x: x_pos,
            original_y: y_pos,
            original_width: width,
            original_height: height,
            needs_desktop_redraw: false,
        }
    }

    pub fn draw(&self, buffer: &mut Buffer2D, focused: bool) {
        if !self.is_open || self.is_minimized {
            return;
        }

        let header_color = ColorCode::new(
            Color::White,
            if focused {
                Color::Blue
            } else {
                Color::DarkGray
            },
        );
        let header_row = self.y_pos;
        for col in 0..self.width {
            buffer[header_row][self.x_pos + col] = ScreenChar::new(b' ', header_color);
        }

        let controls_width = self.width.min(6);
        let title_width = self.width.saturating_sub(controls_width);
        let name_bytes = self.name.as_bytes();
        let start = title_width.saturating_sub(name_bytes.len()) / 2;
        for (i, &b) in name_bytes.iter().enumerate() {
            if start + i < title_width {
                buffer[header_row][self.x_pos + start + i] = ScreenChar::new(b, header_color);
            }
        }

        for offset in 0..controls_width {
            let col = self.x_pos + self.width - controls_width + offset;
            buffer[header_row][col] = ScreenChar::new(b' ', header_color);
        }

        for row in self.y_pos + 1..(self.y_pos + self.height).min(BUFFER_HEIGHT - 1) {
            for col in self.x_pos..self.x_pos + self.width {
                buffer[row][col] =
                    ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Black));
            }
        }

        for (row_idx, row) in self.contents.iter().enumerate() {
            let screen_row = self.y_pos + 1 + row_idx;
            for (col_idx, &ch) in row.iter().enumerate() {
                let screen_col = self.x_pos + col_idx;
                if screen_row < BUFFER_HEIGHT - 1
                    && screen_row < self.y_pos + self.height
                    && screen_col < BUFFER_WIDTH
                    && screen_col < self.x_pos + self.width
                {
                    buffer[screen_row][screen_col] = ch;
                }
            }
        }

        // Draw new cursor
        let cursor_row = self.y_pos + 1 + self.current_line;
        let cursor_col = self.x_pos + self.cursor_pos;
        if cursor_row < BUFFER_HEIGHT - 1
            && cursor_col < BUFFER_WIDTH
            && self.cursor_pos < self.width
            && self.current_line < self.contents.len()
            && self.name == "Terminal"
        {
            buffer[cursor_row][cursor_col] =
                ScreenChar::new(b'_', ColorCode::new(Color::White, Color::Black));
        }
    }

    pub fn move_window(&mut self, dx: isize, dy: isize) {
        let new_x = (self.x_pos as isize + dx)
            .max(0)
            .min((BUFFER_WIDTH - self.width) as isize) as usize;

        let new_y = (self.y_pos as isize + dy)
            .max(0)
            .min((BUFFER_HEIGHT - self.height - 1) as isize) as usize;

        if new_x != self.x_pos || new_y != self.y_pos {
            self.x_pos = new_x;
            self.y_pos = new_y;
            self.needs_redraw = true;
        }
    }

    fn toggle_fullscreen(&mut self) {
        if self.is_fullscreen {
            self.x_pos = self.original_x;
            self.y_pos = self.original_y;
            self.width = self.original_width;
            self.height = self.original_height;
            self.is_fullscreen = false;
        } else {
            self.original_x = self.x_pos;
            self.original_y = self.y_pos;
            self.original_width = self.width;
            self.original_height = self.height;
            self.x_pos = 0;
            self.y_pos = 0;
            self.width = BUFFER_WIDTH;
            self.height = BUFFER_HEIGHT - 1;
            self.is_fullscreen = true;
        }

        let content_height = self.height - 1;
        let mut resized = alloc::vec![
            alloc::vec![ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Black)); self.width];
            content_height
        ];
        let start = self.contents.len().saturating_sub(content_height);
        for (new_row, old_row) in self.contents.iter().skip(start).enumerate() {
            let length = old_row.len().min(self.width);
            resized[new_row][..length].copy_from_slice(&old_row[..length]);
        }
        self.contents = resized;
        self.current_line = self
            .current_line
            .saturating_sub(start)
            .min(content_height - 1);
        self.cursor_pos = self.cursor_pos.min(self.width - 1);
        self.needs_redraw = true;
    }
}

pub struct WindowManager {
    windows: Vec<Window>,
    focus_idx: usize,
}

impl WindowManager {
    pub fn new() -> Self {
        WindowManager {
            windows: Vec::new(),
            focus_idx: 0,
        }
    }

    pub fn add(&mut self, w: Window) -> usize {
        self.windows.push(w);
        self.windows.len() - 1
    }

    pub fn focus(&mut self, idx: usize) {
        if idx < self.windows.len() {
            self.focus_idx = idx;
        }
    }

    pub fn set_focus(&mut self, idx: usize) {
        if idx < self.windows.len() {
            self.focus_idx = idx;
        }
    }

    pub fn raise(&mut self, idx: usize) {
        if idx >= self.windows.len() {
            return;
        }
        let window = self.windows.remove(idx);
        self.windows.push(window);
        self.focus_idx = self.windows.len() - 1;
    }

    pub fn launch(&mut self, idx: usize) {
        self.raise(idx);
        if let Some(window) = self.windows.last_mut() {
            window.is_open = true;
            window.is_minimized = false;
            if window.name == "Clock" {
                crate::apps::clock::update_time(window);
            }
        }
    }

    pub fn window_mut(&mut self, idx: usize) -> Option<&mut Window> {
        self.windows.get_mut(idx)
    }

    pub fn focus_index(&self) -> usize {
        self.focus_idx
    }

    pub fn get_focused_mut(&mut self) -> Option<&mut Window> {
        if self.focus_idx < self.windows.len() {
            self.windows
                .get_mut(self.focus_idx)
                .filter(|window| window.is_open && !window.is_minimized)
        } else {
            None
        }
    }

    pub fn focus_next(&mut self) {
        if !self.windows.is_empty() {
            for step in 1..=self.windows.len() {
                let candidate = (self.focus_idx + step) % self.windows.len();
                if self.windows[candidate].is_open && !self.windows[candidate].is_minimized {
                    self.focus_idx = candidate;
                    break;
                }
            }
        }
    }

    pub fn focus_prev(&mut self) {
        if !self.windows.is_empty() {
            self.focus_idx = (self.focus_idx + self.windows.len() - 1) % self.windows.len();
        }
    }

    pub fn windows(&self) -> &Vec<Window> {
        &self.windows
    }
}

const APP_ICONS: [AppIcon; 6] = [
    AppIcon::Terminal,
    AppIcon::Files,
    AppIcon::Clock,
    AppIcon::Settings,
    AppIcon::Partitions,
    AppIcon::Browser,
];
const APP_LABELS: [&[u8]; 6] = [
    b"Terminal",
    b"Files",
    b"Clock",
    b"Settings",
    b"Partitions",
    b"Browser",
];
const DESKTOP_ICON_COLUMNS: [usize; 6] = [1, 11, 21, 31, 41, 55];

fn draw_desktop_icons(buffer: &mut Buffer2D) {
    for (index, label) in APP_LABELS.iter().enumerate() {
        let start = DESKTOP_ICON_COLUMNS[index];
        for (offset, character) in label.iter().enumerate() {
            buffer[4][start + offset] =
                ScreenChar::new(*character, ColorCode::new(Color::White, DESKTOP_BG));
        }
    }
}

fn draw_start_menu(buffer: &mut Buffer2D) {
    const MENU_WIDTH: usize = 50;
    for row in 7..BUFFER_HEIGHT - 1 {
        for col in 0..MENU_WIDTH {
            buffer[row][col] = ScreenChar::new(b' ', ColorCode::new(Color::White, Color::DarkGray));
        }
    }
    for character in b"NebulaOS".iter().copied().enumerate() {
        buffer[7][2 + character.0] =
            ScreenChar::new(character.1, ColorCode::new(Color::White, Color::Blue));
    }
    for (offset, character) in b"Applications".iter().copied().enumerate() {
        buffer[8][2 + offset] =
            ScreenChar::new(character, ColorCode::new(Color::LightCyan, Color::DarkGray));
    }
    for (offset, character) in b"F1 menu  1-6 launch".iter().copied().enumerate() {
        buffer[9][2 + offset] =
            ScreenChar::new(character, ColorCode::new(Color::LightGray, Color::DarkGray));
    }

    for (index, label) in APP_LABELS.iter().enumerate() {
        let row = 10 + index / 2 * 3;
        let column = index % 2 * 25;
        for col in column..column + 25 {
            buffer[row][col] = ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Black));
        }
        for (offset, character) in label.iter().enumerate() {
            buffer[row + 1][column + 4 + offset] =
                ScreenChar::new(*character, ColorCode::new(Color::White, Color::Black));
        }
    }
}

fn draw_taskbar(buffer: &mut Buffer2D) {
    let y = BUFFER_HEIGHT - 1;
    for col in 0..BUFFER_WIDTH {
        buffer[y][col] = ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Black));
    }
    for col in 0..10 {
        buffer[y][col] = ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Blue));
    }
    for (offset, character) in b"START".iter().enumerate() {
        buffer[y][2 + offset] =
            ScreenChar::new(*character, ColorCode::new(Color::White, Color::Blue));
    }
    for (offset, character) in b"NEBULA OS".iter().enumerate() {
        let col = BUFFER_WIDTH - 11 + offset;
        buffer[y][col] =
            ScreenChar::new(*character, ColorCode::new(Color::LightCyan, Color::Black));
    }
}

pub struct Desktop {
    back_buffer: Buffer2D,
}

impl Desktop {
    pub fn new() -> Self {
        let back_buffer = [[ScreenChar {
            ascii_character: b' ',
            color_code: ColorCode::new(Color::White, DESKTOP_BG),
        }; BUFFER_WIDTH]; BUFFER_HEIGHT];

        Self { back_buffer }
    }

    fn initialize_background(&mut self) {
        for row in 0..BUFFER_HEIGHT {
            for col in 0..BUFFER_WIDTH {
                self.back_buffer[row][col] = ScreenChar {
                    ascii_character: b' ',
                    color_code: ColorCode::new(Color::White, DESKTOP_BG),
                };
            }
        }
    }

    fn render(
        &self,
        wm: &WindowManager,
        browser_state: &crate::apps::browser::BrowserState,
        framebuffer: &mut Framebuffer,
        cursor: MouseSnapshot,
        menu_open: bool,
        aurora_wallpaper: bool,
        cursor_visible: bool,
    ) {
        framebuffer.draw_wallpaper(aurora_wallpaper);
        self.draw_icons(framebuffer);

        for row in 0..BUFFER_HEIGHT {
            for col in 0..BUFFER_WIDTH {
                let cell = self.back_buffer[row][col];
                let background = cell.color_code.background_index();
                framebuffer.draw_cell(
                    col,
                    row,
                    cell.ascii_character,
                    Color::from_index(cell.color_code.foreground_index()),
                    Color::from_index(background),
                    background == DESKTOP_BG as u8,
                    BUFFER_WIDTH,
                    BUFFER_HEIGHT,
                );
            }
        }

        if let Some(browser_index) = wm
            .windows()
            .iter()
            .position(|window| window.name == "Browser" && window.is_open && !window.is_minimized)
        {
            let windows = wm.windows();
            let browser = &windows[browser_index];
            let covered = windows[browser_index + 1..].iter().any(|window| {
                window.is_open
                    && !window.is_minimized
                    && browser.x_pos < window.x_pos + window.width
                    && window.x_pos < browser.x_pos + browser.width
                    && browser.y_pos < window.y_pos + window.height
                    && window.y_pos < browser.y_pos + browser.height
            });
            if !covered {
                browser_state.draw(framebuffer, browser);
            }
        }

        for (index, window) in wm.windows().iter().enumerate() {
            if window.is_open && !window.is_minimized {
                framebuffer.draw_window_chrome(
                    window.x_pos,
                    window.y_pos,
                    window.width,
                    window.height,
                    index == wm.focus_index(),
                    BUFFER_WIDTH,
                    BUFFER_HEIGHT,
                );
            }
        }

        if menu_open {
            self.draw_menu_icons(framebuffer);
        }
        if cursor_visible {
            framebuffer.draw_cursor(cursor.x, cursor.y);
        }
        framebuffer.present();
    }

    fn draw_icons(&self, framebuffer: &mut Framebuffer) {
        let cell_width = framebuffer.width() / BUFFER_WIDTH;
        let cell_height = framebuffer.height() / BUFFER_HEIGHT;
        for (index, column) in DESKTOP_ICON_COLUMNS.iter().enumerate() {
            let x = column * cell_width + (8 * cell_width).saturating_sub(40) / 2;
            let y = cell_height + 3;
            framebuffer.draw_app_icon(x, y, APP_ICONS[index]);
        }
    }

    fn draw_menu_icons(&self, framebuffer: &mut Framebuffer) {
        let cell_width = framebuffer.width() / BUFFER_WIDTH;
        let cell_height = framebuffer.height() / BUFFER_HEIGHT;
        for (index, icon) in APP_ICONS.iter().enumerate() {
            let row = 10 + index / 2 * 3;
            let column = index % 2 * 25;
            let x = column * cell_width + cell_width + 2;
            let y = row * cell_height + (3 * cell_height).saturating_sub(40) / 2;
            framebuffer.draw_app_icon(x, y, *icon);
        }
    }
}

#[derive(Clone, Copy)]
struct DesktopPreferences {
    aurora_wallpaper: bool,
    cursor_visible: bool,
    settings_category: SettingsCategory,
    settings_scroll: usize,
    settings_scroll_drag: bool,
}

#[derive(Clone, Copy)]
struct DragStart {
    window_index: usize,
    mouse_x: usize,
    mouse_y: usize,
    window_x: usize,
    window_y: usize,
}

pub fn gui(framebuffer: &mut Framebuffer) -> ! {
    let mut wm = WindowManager::new();
    let mut file_manager_state = crate::apps::file_manager::FileManagerState::new();
    let mut partition_manager_state = crate::apps::partition_manager::PartitionManagerState::new();
    let mut browser_state = crate::apps::browser::BrowserState::new();
    for mut window in [
        crate::apps::terminal::create_window(),
        file_manager_state.create_window(),
        crate::apps::clock::create_window(),
        crate::apps::settings::create_window(),
        partition_manager_state.create_window(),
        browser_state.create_window(),
    ] {
        window.is_open = false;
        wm.add(window);
    }
    wm.focus(0);

    let mut desktop = Desktop::new();
    let mut preferences = DesktopPreferences {
        aurora_wallpaper: false,
        cursor_visible: true,
        settings_category: SettingsCategory::Overview,
        settings_scroll: 0,
        settings_scroll_drag: false,
    };
    let mut menu_open = false;
    let mut previous_mouse = mouse::snapshot();
    let mut dragging = None;
    redraw(
        &mut desktop,
        &wm,
        &browser_state,
        framebuffer,
        previous_mouse,
        menu_open,
        preferences,
    );

    loop {
        hlt();
        crate::xhci::poll_input();

        let current_mouse = mouse::snapshot();
        let mut needs_redraw = current_mouse != previous_mouse;
        if needs_redraw {
            handle_mouse(
                &mut wm,
                previous_mouse,
                current_mouse,
                &mut dragging,
                &mut menu_open,
                &mut preferences,
                &mut file_manager_state,
                &mut browser_state,
                framebuffer.width(),
                framebuffer.height(),
            );
            previous_mouse = current_mouse;
        }

        loop {
            let input = x86_64::instructions::interrupts::without_interrupts(|| {
                INPUT_QUEUE.lock().pop_front()
            });
            let Some(ch) = input else {
                break;
            };
            needs_redraw = true;
            if ch == b'\t' {
                wm.focus_next();
                continue;
            }
            if ch == 0xF1 {
                menu_open = !menu_open;
                continue;
            }
            if menu_open && (b'1'..=b'6').contains(&ch) {
                wm.launch((ch - b'1') as usize);
                menu_open = false;
                continue;
            }
            if let Some(focused) = wm.get_focused_mut() {
                if focused.name == "File Manager" {
                    file_manager_state.handle_key(focused, ch);
                } else if focused.name == "Partition Manager" {
                    partition_manager_state.handle_key(focused, ch);
                } else if focused.name == "Browser" {
                    browser_state.handle_key(focused, ch);
                } else {
                    handle_input(focused, ch, &mut preferences);
                }
            }
        }

        if needs_redraw {
            redraw(
                &mut desktop,
                &wm,
                &browser_state,
                framebuffer,
                current_mouse,
                menu_open,
                preferences,
            );
        }
    }
}

fn redraw(
    desktop: &mut Desktop,
    wm: &WindowManager,
    browser_state: &crate::apps::browser::BrowserState,
    framebuffer: &mut Framebuffer,
    cursor: MouseSnapshot,
    menu_open: bool,
    preferences: DesktopPreferences,
) {
    desktop.initialize_background();
    draw_desktop_icons(&mut desktop.back_buffer);
    for (index, window) in wm.windows().iter().enumerate() {
        window.draw(&mut desktop.back_buffer, index == wm.focus_index());
    }
    if menu_open {
        draw_start_menu(&mut desktop.back_buffer);
    }
    draw_taskbar(&mut desktop.back_buffer);
    desktop.render(
        wm,
        browser_state,
        framebuffer,
        cursor,
        menu_open,
        preferences.aurora_wallpaper,
        preferences.cursor_visible,
    );
}

fn handle_mouse(
    wm: &mut WindowManager,
    previous: MouseSnapshot,
    current: MouseSnapshot,
    dragging: &mut Option<DragStart>,
    menu_open: &mut bool,
    preferences: &mut DesktopPreferences,
    file_manager_state: &mut crate::apps::file_manager::FileManagerState,
    browser_state: &mut crate::apps::browser::BrowserState,
    screen_width: usize,
    screen_height: usize,
) {
    let left_was_down = previous.buttons & 1 != 0;
    let left_is_down = current.buttons & 1 != 0;
    if left_is_down && !left_was_down {
        preferences.settings_scroll_drag = false;
        let column = (current.x * BUFFER_WIDTH / screen_width).min(BUFFER_WIDTH - 1);
        let row = (current.y * BUFFER_HEIGHT / screen_height).min(BUFFER_HEIGHT - 1);
        if row == BUFFER_HEIGHT - 1 {
            if column < 10 {
                *menu_open = !*menu_open;
            } else {
                *menu_open = false;
            }
            return;
        }

        if *menu_open {
            if column < 50 && (7..BUFFER_HEIGHT - 1).contains(&row) {
                if row >= 10 {
                    let app_row = (row - 10) / 3;
                    let app_column = usize::from(column >= 25);
                    let index = app_row * 2 + app_column;
                    if index < APP_ICONS.len() {
                        wm.launch(index);
                        *menu_open = false;
                    }
                }
                return;
            }
            *menu_open = false;
        }

        let hit = wm
            .windows()
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, window)| {
                if window.is_open
                    && !window.is_minimized
                    && column >= window.x_pos
                    && column < window.x_pos + window.width
                    && row >= window.y_pos
                    && row < window.y_pos + window.height
                {
                    Some(index)
                } else {
                    None
                }
            });
        if let Some(index) = hit {
            wm.raise(index);
            let index = wm.focus_index();
            let window = wm.window_mut(index).unwrap();
            if window.name == "Settings" && row > window.y_pos {
                let content_row = row - window.y_pos - 1;
                let local_column = column - window.x_pos;
                if local_column < settings::SIDEBAR_WIDTH {
                    if let Some(category) = settings::category_for_sidebar_row(content_row) {
                        preferences.settings_category = category;
                        preferences.settings_scroll = 0;
                    }
                } else if local_column == window.width.saturating_sub(2)
                    && settings::max_scroll(window, preferences.settings_category) > 0
                    && settings::is_scrollbar_row(window, content_row)
                {
                    preferences.settings_scroll = settings::scroll_from_track_row(
                        window,
                        preferences.settings_category,
                        content_row,
                    );
                    preferences.settings_scroll_drag = true;
                } else if local_column > settings::SIDEBAR_WIDTH
                    && settings::is_scrollbar_row(window, content_row)
                {
                    if let Some(action) = settings::setting_for_content_row(
                        preferences.settings_category,
                        preferences.settings_scroll,
                        content_row.saturating_sub(settings::VIEWPORT_START),
                    ) {
                        apply_settings_action(action, preferences);
                    }
                }
                crate::apps::settings::refresh(
                    window,
                    preferences.aurora_wallpaper,
                    preferences.cursor_visible,
                    preferences.settings_category,
                    preferences.settings_scroll,
                );
            } else if window.name == "File Manager" && row > window.y_pos {
                file_manager_state.handle_click(
                    window,
                    row - window.y_pos - 1,
                    column - window.x_pos,
                );
            } else if window.name == "Browser" && row > window.y_pos {
                browser_state.handle_click(window, column, row);
            }
            let local_x = column - window.x_pos;
            let controls_width = window.width.min(6);
            let controls_start = window.width - controls_width;
            if row == window.y_pos && local_x >= controls_start {
                let control = (local_x - controls_start) * 3 / controls_width;
                match control {
                    0 => window.is_minimized = true,
                    1 => window.toggle_fullscreen(),
                    _ => {
                        window.is_open = false;
                        window.is_minimized = false;
                    }
                }
            } else if row == window.y_pos {
                *dragging = Some(DragStart {
                    window_index: index,
                    mouse_x: current.x,
                    mouse_y: current.y,
                    window_x: window.x_pos,
                    window_y: window.y_pos,
                });
            }
        } else if (1..5).contains(&row) {
            if let Some(index) = DESKTOP_ICON_COLUMNS
                .iter()
                .position(|start| column >= *start && column < *start + 8)
            {
                wm.launch(index);
            }
        }
    } else if left_is_down {
        if preferences.settings_scroll_drag {
            let settings_index = wm
                .windows()
                .iter()
                .position(|window| window.name == "Settings" && window.is_open);
            if let Some(index) = settings_index {
                if let Some(window) = wm.window_mut(index) {
                    let row = (current.y * BUFFER_HEIGHT / screen_height).min(BUFFER_HEIGHT - 1);
                    let content_row = row.saturating_sub(window.y_pos + 1);
                    preferences.settings_scroll = settings::scroll_from_track_row(
                        window,
                        preferences.settings_category,
                        content_row,
                    );
                    settings::refresh(
                        window,
                        preferences.aurora_wallpaper,
                        preferences.cursor_visible,
                        preferences.settings_category,
                        preferences.settings_scroll,
                    );
                }
            }
        } else if let Some(start) = dragging {
            let dx = (current.x as isize - start.mouse_x as isize) * BUFFER_WIDTH as isize
                / screen_width as isize;
            let dy = (current.y as isize - start.mouse_y as isize) * BUFFER_HEIGHT as isize
                / screen_height as isize;
            if let Some(window) = wm.window_mut(start.window_index) {
                let target_x = start.window_x as isize + dx;
                let target_y = start.window_y as isize + dy;
                window.move_window(
                    target_x - window.x_pos as isize,
                    target_y - window.y_pos as isize,
                );
            }
        }
    } else {
        *dragging = None;
        preferences.settings_scroll_drag = false;
    }
}

fn apply_settings_action(action: SettingAction, preferences: &mut DesktopPreferences) {
    match action {
        SettingAction::ToggleWallpaper => {
            preferences.aurora_wallpaper = !preferences.aurora_wallpaper;
        }
        SettingAction::ToggleCursor => {
            preferences.cursor_visible = !preferences.cursor_visible;
        }
    }
}

fn handle_input(window: &mut Window, ch: u8, preferences: &mut DesktopPreferences) {
    if window.name == "Settings" {
        match ch {
            b'[' | b'<' => {
                preferences.settings_category =
                    settings::next_category(preferences.settings_category, -1);
                preferences.settings_scroll = 0;
            }
            b']' | b'>' => {
                preferences.settings_category =
                    settings::next_category(preferences.settings_category, 1);
                preferences.settings_scroll = 0;
            }
            b'^' => preferences.settings_scroll = preferences.settings_scroll.saturating_sub(1),
            b'v' => {
                preferences.settings_scroll = preferences
                    .settings_scroll
                    .saturating_add(1)
                    .min(settings::max_scroll(window, preferences.settings_category));
            }
            b'1' => apply_settings_action(SettingAction::ToggleWallpaper, preferences),
            b'2' => apply_settings_action(SettingAction::ToggleCursor, preferences),
            _ => return,
        }
        crate::apps::settings::refresh(
            window,
            preferences.aurora_wallpaper,
            preferences.cursor_visible,
            preferences.settings_category,
            preferences.settings_scroll,
        );
        return;
    }

    if window.name != "Terminal" {
        return;
    }

    if window.move_mode {
        match ch {
            0x1B => {
                // Escape key
                window.move_mode = false;
                return;
            }
            b'w' => window.move_window(0, -1),
            b's' => window.move_window(0, 1),
            b'a' => window.move_window(-1, 0),
            b'd' => window.move_window(1, 0),
            b' ' => window.toggle_fullscreen(),
            _ => {}
        }
        return;
    }

    match ch {
        b'\n' => {
            // Process command
            let command = window.input_buffer.clone();
            window.command_history.push(command.clone());

            // Split command and arguments
            let parts: Vec<&str> = command.split_whitespace().collect();
            if let Some(&cmd) = parts.get(0) {
                if cmd == "crfile" {
                    // Create file command
                    if let Some(&filename) = parts.get(1) {
                        let dir = Dir::root();
                        if dir.create_file(filename).is_some() {
                            add_output_line(window, "File created");
                        } else {
                            add_output_line(window, "Error creating file");
                        }
                    } else {
                        add_output_line(window, "Usage: crfile <filename>");
                    }
                    add_new_line(window);
                    window.input_buffer.clear();
                    window.cursor_pos = 2;
                    return;
                } else if cmd == "list" {
                    // List directory contents
                    let dir = Dir::root();
                    for entry in dir.read() {
                        let mut name = entry.name();
                        if entry.is_dir() {
                            name.push('/');
                        }
                        add_output_line(window, &name);
                    }
                    add_new_line(window);
                    window.input_buffer.clear();
                    window.cursor_pos = 2;
                    return;
                } else if cmd == "read" {
                    // Read file contents
                    if let Some(&filename) = parts.get(1) {
                        if let Some(file) = File::open(filename) {
                            let content = file.read_to_string();
                            for line in content.split('\n') {
                                add_output_line(window, line);
                            }
                        } else {
                            add_output_line(window, "File not found");
                        }
                    } else {
                        add_output_line(window, "Usage: read <filename>");
                    }
                    add_new_line(window);
                    window.input_buffer.clear();
                    window.cursor_pos = 2;
                    return;
                } else if cmd == "edit" {
                    // Edit (overwrite) file contents
                    if parts.len() >= 3 {
                        let filename = parts[1];
                        // join all remaining args as the new content
                        let new_content = parts[2..].join(" ");
                        if let Some(mut file) = File::open(filename) {
                            // write() takes a &[u8] and returns Result<(), ()>
                            if file.write(new_content.as_bytes()).is_ok() {
                                add_output_line(window, "File updated");
                            } else {
                                add_output_line(window, "Error writing file");
                            }
                        } else {
                            add_output_line(window, "File not found");
                        }
                    } else {
                        add_output_line(window, "Usage: edit <filename> <new content>");
                    }
                    add_new_line(window);
                    window.input_buffer.clear();
                    window.cursor_pos = 2;
                    return;
                }
            }

            // Handle other commands
            let response = if command == "version" {
                "NebulaOS version 0.0.1"
            } else if command == "clear" {
                // Reset terminal content to initial state
                window.contents = alloc::vec![
                    alloc::vec![ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Black)); window.width];
                    window.height - 1
                ];

                // Add initial prompt
                let prompt = b"> ";
                for (i, &ch) in prompt.iter().enumerate() {
                    window.contents[0][i] =
                        ScreenChar::new(ch, ColorCode::new(Color::White, Color::Black));
                }

                window.current_line = 0;
                window.cursor_pos = 2;
                window.input_buffer.clear();
                window.needs_redraw = true;
                return;
            } else if command == "shutdown" {
                crate::exit_qemu(crate::QemuExitCode::Success);
                crate::hlt_loop();
            } else if command == "install" {
                crate::nebula_fs::zfs::format(0, 0);
                "NebulaFS formatted successfully"
            } else if command == "neofetch" {
                // ASCII art: big "N" in a circle
                let art = r"
      NNNNNNN
     N
    N  N
   N    N
  N      N
  N        N
 N          N
  N        N
   N      N
    N    N
                    ";
                for line in art.lines() {
                    add_output_line(window, line);
                }
                add_new_line(window);
                window.input_buffer.clear();
                window.cursor_pos = 2;
                return;
            } else if command == "reboot" {
                crate::reboot();
            } else if command == "help" {
                "clear    | clear terminal\n\
                 crfile   | create file\n\
                 edit     | edit (overwrite) file\n\
                 help     | list of commands\n\
                 install  | format NebulaFS\n\
                 list     | list files in root\n\
                 neofetch | to flex that you use NebulaOS btw\n\
                 read     | read file\n\
                 reboot   | restart system\n\
                 shutdown | power off system\n\
                 version  | shows OS version\n\
                 [TAB]    | enter move mode (move with WASD)\n\
                 [SPACE]  | toggle fullscreen"
            } else if !command.is_empty() {
                "Unknown command"
            } else {
                ""
            };

            // Process response with potential newlines
            if !response.is_empty() {
                for line in response.split('\n') {
                    add_output_line(window, line);
                }
            }

            // THEN add new prompt line
            add_new_line(window);
            window.input_buffer.clear();
            window.cursor_pos = 2;
        }
        0x08 => {
            // Backspace
            if window.cursor_pos > 2 && !window.input_buffer.is_empty() {
                window.input_buffer.pop();
                window.cursor_pos -= 1;
                window.contents[window.current_line][window.cursor_pos] =
                    ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Black));
            }
        }
        0x09 => {
            // Tab key
            window.move_mode = true;
            return;
        }
        _ => {
            // Allow space (0x20) and all printable ASCII characters
            if window.cursor_pos < window.width && (ch == b' ' || ch.is_ascii_graphic()) {
                window.input_buffer.push(ch as char);
                window.contents[window.current_line][window.cursor_pos] =
                    ScreenChar::new(ch, ColorCode::new(Color::White, Color::Black));
                window.cursor_pos += 1;
            }
        }
    }

    window.needs_redraw = true;
}

fn add_new_line(window: &mut Window) {
    window.needs_redraw = true;
    window.current_line += 1;
    if window.current_line >= window.height - 1 {
        // Scroll up
        window.contents.remove(0);
        window.contents.push(alloc::vec![ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Black)); window.width]);
        window.current_line = window.height - 2;
    }

    // Add new prompt
    let prompt = b"> ";
    for (i, &ch) in prompt.iter().enumerate() {
        window.contents[window.current_line][i] =
            ScreenChar::new(ch, ColorCode::new(Color::White, Color::Black));
    }
}

fn add_output_line(window: &mut Window, text: &str) {
    window.needs_redraw = true;

    let bytes = text.as_bytes();
    let max_len = window.width.min(bytes.len());

    window.current_line += 1;
    if window.current_line >= window.height - 1 {
        // Scroll up both contents and maintain current_line position
        window.contents.remove(0);
        window.contents.push(alloc::vec![ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Black)); window.width]);
        window.current_line = window.height - 2;
    }

    // Add output without prompt
    for (i, &ch) in bytes.iter().take(max_len).enumerate() {
        window.contents[window.current_line][i] =
            ScreenChar::new(ch, ColorCode::new(Color::White, Color::Black));
    }
}
