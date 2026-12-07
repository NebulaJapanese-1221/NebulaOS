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

use crate::userspace::apps::settings::SettingsApp;
use crate::userspace::apps::terminal::TerminalApp;
use crate::userspace::apps::file_manager::FileManagerApp;

#[derive(Clone, Copy)]
pub struct WindowRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Default for WindowRect {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        }
    }
}

pub struct WindowManager {
    screen_width: u32,
    screen_height: u32,
    pointer_x: u32,
    pointer_y: u32,
    previous_buttons: u8,
    launcher_open: bool,
    settings_window: Option<WindowRect>,
    terminal_window: Option<WindowRect>,
    task_manager_window: Option<WindowRect>,
    file_manager_window: Option<WindowRect>,
    terminal_focused: bool,
    file_manager_focused: bool,
    dragging: Option<(WindowKind, u32, u32)>,
}

#[derive(Clone, Copy)]
enum WindowKind {
    Settings,
    Terminal,
    TaskManager,
    FileManager,
}

impl WindowManager {
    pub fn new(screen_width: u32, screen_height: u32) -> Self {
        Self {
            screen_width,
            screen_height,
            pointer_x: screen_width / 2,
            pointer_y: screen_height / 2,
            previous_buttons: 0,
            launcher_open: false,
            settings_window: None,
            terminal_window: None,
            task_manager_window: None,
            file_manager_window: None,
            terminal_focused: false,
            file_manager_focused: false,
            dragging: None,
        }
    }

    pub fn pointer(&self) -> (u32, u32) {
        (self.pointer_x, self.pointer_y)
    }

    pub fn launcher_open(&self) -> bool {
        self.launcher_open
    }

    pub fn settings_window(&self) -> Option<WindowRect> {
        self.settings_window
    }

    pub fn terminal_window(&self) -> Option<WindowRect> {
        self.terminal_window
    }

    pub fn terminal_focused(&self) -> bool {
        self.terminal_focused && self.terminal_window.is_some()
    }

    pub fn file_manager_window(&self) -> Option<WindowRect> {
        self.file_manager_window
    }

    pub fn file_manager_focused(&self) -> bool {
        self.file_manager_focused && self.file_manager_window.is_some()
    }

    pub fn task_manager_window(&self) -> Option<WindowRect> {
        self.task_manager_window
    }

    pub fn handle_escape(&mut self) -> bool {
        if self.launcher_open {
            self.launcher_open = false;
            return true;
        }
        if self.terminal_focused && self.terminal_window.take().is_some() {
            self.terminal_focused = false;
            self.dragging = None;
            return true;
        }
        if self.file_manager_focused && self.file_manager_window.take().is_some() {
            self.file_manager_focused = false;
            self.dragging = None;
            return true;
        }
        if self.settings_window.take().is_some() {
            self.dragging = None;
            return true;
        }
        if self.task_manager_window.take().is_some() {
            self.dragging = None;
            return true;
        }
        false
    }

    pub fn handle_mouse(
        &mut self,
        delta_x: i16,
        delta_y: i16,
        buttons: u8,
        scroll_delta: i8,
        settings: &mut SettingsApp,
    ) -> bool {
        let old_x = self.pointer_x;
        let old_y = self.pointer_y;
        self.pointer_x = (self.pointer_x as i32 + delta_x as i32)
            .clamp(0, self.screen_width.saturating_sub(1) as i32) as u32;
        self.pointer_y = (self.pointer_y as i32 + delta_y as i32)
            .clamp(0, self.screen_height.saturating_sub(1) as i32) as u32;

        let left_down = buttons & 1 != 0;
        let left_pressed = left_down && self.previous_buttons & 1 == 0;
        let mut changed = old_x != self.pointer_x || old_y != self.pointer_y;

        if scroll_delta != 0 {
            if let Some(window) = self.settings_window {
                if self.pointer_x >= window.x
                    && self.pointer_x < window.x + window.width
                    && self.pointer_y >= window.y
                    && self.pointer_y < window.y + window.height
                {
                    changed |= settings.handle_scroll(
                        window.x,
                        window.y,
                        self.pointer_x,
                        self.pointer_y,
                        scroll_delta,
                    );
                }
            }
            if let Some(window) = self.file_manager_window {
                if self.pointer_x >= window.x
                    && self.pointer_x < window.x + window.width
                    && self.pointer_y >= window.y
                    && self.pointer_y < window.y + window.height
                {
                    changed = true;
                }
            }
        }

        if let (Some((kind, offset_x, offset_y)), true) = (self.dragging, left_down) {
            let window = match kind {
                WindowKind::Settings => self.settings_window.as_mut(),
                WindowKind::Terminal => self.terminal_window.as_mut(),
                WindowKind::TaskManager => self.task_manager_window.as_mut(),
                WindowKind::FileManager => self.file_manager_window.as_mut(),
            };
            if let Some(window) = window {
                let max_x = self.screen_width.saturating_sub(window.width);
                let max_y = self.screen_height.saturating_sub(window.height);
                window.x = self.pointer_x.saturating_sub(offset_x).min(max_x);
                window.y = self.pointer_y.saturating_sub(offset_y).min(max_y);
                changed = true;
            }
        }

        if !left_down {
            self.dragging = None;
        }

        if left_pressed {
            changed |= self.handle_click(settings);
        }
        self.previous_buttons = buttons;
        changed
    }

    pub fn handle_task_manager_launch(&mut self, screen_width: u32, screen_height: u32) {
        let width = screen_width.saturating_sub(48).min(540);
        let height = screen_height.saturating_sub(80).min(400);
        self.task_manager_window = Some(WindowRect {
            x: screen_width.saturating_sub(width) / 2,
            y: 58 + screen_height.saturating_sub(58 + height) / 2,
            width,
            height,
        });
    }

    pub fn handle_key(&self, byte: u8, terminal: &mut TerminalApp) -> bool {
        if self.terminal_focused() {
            terminal.handle_key(byte);
            return true;
        }
        false
    }

    pub fn handle_file_manager_key(&mut self, byte: u8, file_manager: &mut FileManagerApp) -> bool {
        if self.file_manager_focused() {
            if let Some(window) = self.file_manager_window {
                file_manager.handle_key(byte);
                return true;
            }
        }
        false
    }

    pub fn handle_file_manager_mouse(&mut self, file_manager: &mut FileManagerApp, buttons: u8) -> bool {
        if self.file_manager_focused() {
            if let Some(window) = self.file_manager_window {
                return file_manager.handle_mouse(self.pointer_x, self.pointer_y, buttons, window);
            }
        }
        false
    }

    pub fn handle_file_manager_scroll(&mut self, file_manager: &mut FileManagerApp, delta: i8) -> bool {
        if self.file_manager_focused() {
            if let Some(window) = self.file_manager_window {
                if self.pointer_x >= window.x
                    && self.pointer_x < window.x + window.width
                    && self.pointer_y >= window.y
                    && self.pointer_y < window.y + window.height
                {
                    file_manager.handle_scroll(delta);
                    return true;
                }
            }
        }
        false
    }

    pub fn handle_task_manager_key(&mut self, byte: u8) -> bool {
        let changed = if let Some(window) = self.task_manager_window {
            let task_manager_focused = true; // Simplified for now
            task_manager_focused
        } else {
            false
        };
        changed
    }

    fn handle_click(&mut self, settings: &mut SettingsApp) -> bool {
        if self.pointer_y < 42 && (12..132).contains(&self.pointer_x) {
            self.launcher_open = !self.launcher_open;
            self.dragging = None;
            return true;
        }

        if let Some(window) = self.terminal_window {
            if self.pointer_y >= window.y && self.pointer_y < window.y + 42 {
                self.terminal_focused = true;
                if self.pointer_x >= window.x + window.width.saturating_sub(42) {
                    self.terminal_window = None;
                    self.terminal_focused = false;
                    self.dragging = None;
                } else {
                    self.dragging = Some((WindowKind::Terminal, self.pointer_x - window.x, self.pointer_y - window.y));
                }
                return true;
            }
            if self.pointer_x >= window.x
                && self.pointer_x < window.x + window.width
                && self.pointer_y >= window.y
                && self.pointer_y < window.y + window.height
            {
                self.terminal_focused = true;
                self.launcher_open = false;
                return true;
            }
        }

        if let Some(window) = self.settings_window {
            if self.pointer_y >= window.y && self.pointer_y < window.y + 42 {
                self.terminal_focused = false;
                if self.pointer_x >= window.x + window.width.saturating_sub(42) {
                    self.settings_window = None;
                    self.terminal_focused = false;
                    self.dragging = None;
                } else {
                    self.dragging = Some((WindowKind::Settings, self.pointer_x - window.x, self.pointer_y - window.y));
                }
                return true;
            }

            if self.pointer_x >= window.x
                && self.pointer_x < window.x + window.width
                && self.pointer_y >= window.y
                && self.pointer_y < window.y + window.height
            {
                self.terminal_focused = false;
                return settings.handle_click(window.x, window.y, self.pointer_x, self.pointer_y);
            }
        }

        if let Some(window) = self.task_manager_window {
            if self.pointer_y >= window.y && self.pointer_y < window.y + 42 {
                if self.pointer_x >= window.x + window.width.saturating_sub(42) {
                    self.task_manager_window = None;
                    self.dragging = None;
                } else {
                    self.dragging = Some((WindowKind::TaskManager, self.pointer_x - window.x, self.pointer_y - window.y));
                }
                return true;
            }

            if self.pointer_x >= window.x
                && self.pointer_x < window.x + window.width
                && self.pointer_y >= window.y
                && self.pointer_y < window.y + window.height
            {
                return true;
            }
        }

        if let Some(window) = self.file_manager_window {
            if self.pointer_y >= window.y && self.pointer_y < window.y + 42 {
                self.terminal_focused = false;
                self.file_manager_focused = true;
                if self.pointer_x >= window.x + window.width.saturating_sub(42) {
                    self.file_manager_window = None;
                    self.file_manager_focused = false;
                    self.dragging = None;
                } else {
                    self.dragging = Some((WindowKind::FileManager, self.pointer_x - window.x, self.pointer_y - window.y));
                }
                return true;
            }

            if self.pointer_x >= window.x
                && self.pointer_x < window.x + window.width
                && self.pointer_y >= window.y
                && self.pointer_y < window.y + window.height
            {
                self.terminal_focused = false;
                self.file_manager_focused = true;
                return true;
            }
        }

        if self.launcher_open {
            let settings_selected = (24..238).contains(&self.pointer_x)
                && (124..174).contains(&self.pointer_y);
            let terminal_selected = (24..238).contains(&self.pointer_x)
                && (174..220).contains(&self.pointer_y);
            let task_manager_selected = (24..238).contains(&self.pointer_x)
                && (220..266).contains(&self.pointer_y);
            let file_manager_selected = (24..238).contains(&self.pointer_x)
                && (266..312).contains(&self.pointer_y);
            self.launcher_open = false;
            if settings_selected {
                self.open_settings();
            } else if terminal_selected {
                self.open_terminal();
            } else if task_manager_selected {
                let width = self.screen_width.saturating_sub(48).min(540);
                let height = self.screen_height.saturating_sub(80).min(400);
                self.task_manager_window = Some(WindowRect {
                    x: self.screen_width.saturating_sub(width) / 2,
                    y: 58 + self.screen_height.saturating_sub(58 + height) / 2,
                    width,
                    height,
                });
            } else if file_manager_selected {
                self.open_file_manager();
            }
            return true;
        }

        false
    }

    fn open_settings(&mut self) {
        let width = self.screen_width.saturating_sub(48).min(540);
        let height = self.screen_height.saturating_sub(80).min(360);
        self.settings_window = Some(WindowRect {
            x: self.screen_width.saturating_sub(width) / 2,
            y: 58 + self.screen_height.saturating_sub(58 + height) / 2,
            width,
            height,
        });
        self.terminal_focused = false;
        self.file_manager_focused = false;
    }

    fn open_terminal(&mut self) {
        let width = self.screen_width.saturating_sub(48).min(560);
        let height = self.screen_height.saturating_sub(80).min(380);
        self.terminal_window = Some(WindowRect {
            x: self.screen_width.saturating_sub(width) / 2,
            y: 58 + self.screen_height.saturating_sub(58 + height) / 2,
            width,
            height,
        });
        self.terminal_focused = true;
        self.file_manager_focused = false;
    }

    fn open_file_manager(&mut self) {
        let width = self.screen_width.saturating_sub(48).min(720);
        let height = self.screen_height.saturating_sub(80).min(500);
        self.file_manager_window = Some(WindowRect {
            x: self.screen_width.saturating_sub(width) / 2,
            y: 58 + self.screen_height.saturating_sub(58 + height) / 2,
            width,
            height,
        });
        self.terminal_focused = false;
        self.file_manager_focused = true;
    }

    pub fn launch_task_manager(&mut self, screen_width: u32, screen_height: u32) {
        let width = screen_width.saturating_sub(48).min(540);
        let height = screen_height.saturating_sub(80).min(400);
        self.task_manager_window = Some(WindowRect {
            x: screen_width.saturating_sub(width) / 2,
            y: 58 + screen_height.saturating_sub(58 + height) / 2,
            width,
            height,
        });
    }
}