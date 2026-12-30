use core::num;

use alloc::{borrow::ToOwned, string::String, vec::Vec, vec};
use x86_64::instructions::hlt;
use crate::{
    vga::{Color, ColorCode, ScreenChar, BUFFER_HEIGHT, BUFFER_WIDTH}, 
    interrupts::INPUT_QUEUE, 
    nebula_fs::zfs::{Dir, FileType, File}
};

const DESKTOP_BG: Color = Color::LightBlue;

type Buffer2D = [[ScreenChar; BUFFER_WIDTH]; BUFFER_HEIGHT];

pub struct Window {
    pub contents: Vec<Vec<ScreenChar>>,
    pub name: String,
    pub x_pos: usize,
    pub y_pos: usize,
    pub width: usize,
    pub height: usize,
    pub input_buffer: String,
    pub command_history: Vec<String>,
    pub current_line: usize,
    pub cursor_pos: usize,
    pub needs_redraw: bool,
    pub move_mode: bool,
    pub prev_x: usize,
    pub prev_y: usize,
    pub is_fullscreen: bool,       
    pub original_x: usize,         
    pub original_y: usize,         
    pub original_width: usize,     
    pub original_height: usize,    
    pub needs_desktop_redraw: bool,
}

impl Window {
    pub fn new(name: String, x_pos: usize, y_pos: usize, width: usize, height: usize) -> Self {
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
            input_buffer: String::new(),
            command_history: Vec::new(),
            current_line: 0,
            cursor_pos: 2,  // Start after "> "
            needs_redraw: true,
            move_mode: false,
            prev_x: x_pos,
            prev_y: y_pos,
            is_fullscreen: false,
            original_x: x_pos,
            original_y: y_pos,
            original_width: width,
            original_height: height,
            needs_desktop_redraw: false,
        }
    }

    pub fn draw(&self, buffer: &mut Buffer2D) {
        // Clear previous position if moved
        if self.x_pos != self.prev_x || self.y_pos != self.prev_y {
            self.clear_previous_position(buffer);
        }

        // Clear only the previous cursor position
        self.clear_previous_cursor(buffer);

        // Draw header (only if needed)
        let header_color = ColorCode::new(Color::White, Color::Blue);
        let header_row = self.y_pos;
        for col in 0..self.width {
            buffer[header_row][self.x_pos + col] = ScreenChar::new(b' ', header_color);
        }

        // Write the name centered in the header
        let name_bytes = self.name.as_bytes();
        let start = (self.width.saturating_sub(name_bytes.len())) / 2;
        for (i, &b) in name_bytes.iter().enumerate() {
            if start + i < self.width {
                buffer[header_row][self.x_pos + start + i] = ScreenChar::new(b, header_color);
            }
        }

        // Draw window contents
        for (row_idx, row) in self.contents.iter().enumerate() {
            let screen_row = self.y_pos + 1 + row_idx;
            for (col_idx, &ch) in row.iter().enumerate() {
                let screen_col = self.x_pos + col_idx;
                if screen_row < BUFFER_HEIGHT && screen_col < BUFFER_WIDTH {
                    buffer[screen_row][screen_col] = ch;
                }
            }
        }

        // Draw new cursor
        let cursor_row = self.y_pos + 1 + self.current_line;
        let cursor_col = self.x_pos + self.cursor_pos;
        if cursor_row < BUFFER_HEIGHT && cursor_col < BUFFER_WIDTH {
            buffer[cursor_row][cursor_col] = ScreenChar::new(
                b'_',
                ColorCode::new(Color::White, Color::Black)
            );
        }
    }

    fn clear_previous_cursor(&self, buffer: &mut Buffer2D) {
        let prev_cursor_row = self.y_pos + 1 + self.current_line;
        let prev_cursor_col = self.x_pos + self.cursor_pos;
        if prev_cursor_row < BUFFER_HEIGHT && prev_cursor_col < BUFFER_WIDTH {
            buffer[prev_cursor_row][prev_cursor_col] = ScreenChar::new(
                self.contents[self.current_line][self.cursor_pos].ascii_character,
                ColorCode::new(Color::White, Color::Black)
            );
        }
    } 

    pub fn move_window(&mut self, dx: isize, dy: isize) {
        self.prev_x = self.x_pos;
        self.prev_y = self.y_pos;
        
        // Calculate new position with bounds checking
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

    fn clear_previous_position(&self, buffer: &mut Buffer2D) {
        // Clear previous header with bounds checking
        for col in 0..self.width {
            let screen_col = self.prev_x + col;
            if self.prev_y < BUFFER_HEIGHT && screen_col < BUFFER_WIDTH {
                buffer[self.prev_y][screen_col] = ScreenChar {
                    ascii_character: b' ',
                    color_code: ColorCode::new(Color::White, DESKTOP_BG),
                };
            }
        }
        
        // Clear previous content with bounds checking
        for row in 0..self.height {
            for col in 0..self.width {
                let screen_row = self.prev_y + 1 + row;
                let screen_col = self.prev_x + col;
                if screen_row < BUFFER_HEIGHT && screen_col < BUFFER_WIDTH {
                    buffer[screen_row][screen_col] = ScreenChar {
                        ascii_character: b' ',
                        color_code: ColorCode::new(Color::White, DESKTOP_BG),
                    };
                }
            }
        }
    }
}

pub struct WindowManager {
    windows: Vec<Window>,
    focus_idx: usize,
}

impl WindowManager {
    pub fn new() -> Self {
        WindowManager { windows: Vec::new(), focus_idx: 0 }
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

    pub fn get_focused_mut(&mut self) -> Option<&mut Window> {
        if self.focus_idx < self.windows.len() {
            self.windows.get_mut(self.focus_idx)
        } else {
            None
        }
    }

    pub fn focus_next(&mut self) {
        if !self.windows.is_empty() {
            self.focus_idx = (self.focus_idx + 1) % self.windows.len();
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

pub struct Mouse {
    x: usize,
    y: usize,
    left: bool,
    old_x: usize,
    old_y: usize,
    dragging: bool,
}

impl Mouse {
    pub fn new() -> Self {
        let mut m = Mouse { x: 0, y: 0, left: false, old_x: 0, old_y: 0, dragging: false };
        m.enable_mouse();
        m
    }

    // Enable the PS/2 mouse (command 0xD4 on port 0x64, then 0xD6 on port 0x60)
    fn enable_mouse(&mut self) {
        unsafe {
            use x86_64::instructions::port::Port;
            let mut cmd_port = Port::new(0x64);
            let mut data_port = Port::new(0x60);
            cmd_port.write(0xD4);
            data_port.write(0xD6);
        }
    }

    // Poll for mouse packets and update position/buttons.
    // Implements the PS/2 3-byte packet format (common mode).
    pub fn poll(&mut self) {
        unsafe {
            use x86_64::instructions::port::Port;
            let mut data_port = Port::new(0x60);
            // Read the first byte of a packet
            let b1 = match data_port.read() {
                Ok(b) => b,
                Err(_) => return, // no packet available
            };
            // Read the second and third bytes
            let b2 = match data_port.read() {
                Ok(b) => b,
                Err(_) => return,
            };
            let b3 = match data_port.read() {
                Ok(b) => b,
                Err(_) => return,
            };
            // b1: bits 0-2 = X movement, bits 3-5 = Y movement, bit 6 = left button
            // b2: bits 0-3 = X movement high, bits 4-7 = Y movement high
            // b3: bits 0-2 = button state (bit 0 = left, bit 1 = right, bit 2 = middle)
            // X movement: sign-extend 13 bits
            let mut dx: isize = (b1 & 0x07) as isize | ((b2 & 0x0F) as isize) << 3;
            if dx & 0x1000 != 0 { dx -= 0x2000; }
            // Y movement: sign-extend 13 bits (inverted)
            let mut dy: isize = ((b1 >> 3) & 0x07) as isize | (((b2 & 0xF0) >> 4) as isize) << 3;
            if dy & 0x1000 != 0 { dy -= 0x2000; }
            // Update position (dx, -dy scaled by 2? typical step is 1 or 2; we use raw)
            self.x = (self.x as isize + dx).max(0) as usize;
            self.y = (self.y as isize - dy).max(0) as usize;
            // Update button states from b3
            if b3 & 0x01 != 0 { self.left = true; } else { self.left = false; }
        }
    }

    pub fn position(&self) -> (usize, usize) {
        (self.x, self.y)
    }

    pub fn left_pressed(&self) -> bool {
        self.left
    }

    pub fn set_position(&mut self, x: usize, y: usize) {
        self.x = x;
        self.y = y;
    }

    pub fn set_left(&mut self, left: bool) {
        self.left = left;
    }
}

// Draw a taskbar along the bottom row showing each window's name.
fn draw_taskbar(buffer: &mut Buffer2D, windows: &[Window]) {
    let y = BUFFER_HEIGHT - 1;
    // Clear the row
    for col in 0..BUFFER_WIDTH {
        buffer[y][col] = ScreenChar {
            ascii_character: b' ',
            color_code: ColorCode::new(Color::White, DESKTOP_BG),
        };
    }
    for (i, w) in windows.iter().enumerate() {
        let name_bytes = w.name.as_bytes();
        let n = name_bytes.len().min(10);
        for j in 0..n {
            let col = i * 12 + j;
            if col < BUFFER_WIDTH {
                buffer[y][col] = ScreenChar {
                    ascii_character: name_bytes[j],
                    color_code: ColorCode::new(Color::White, Color::Blue),
                };
            }
        }
    }
}

pub struct Desktop {
    back_buffer: Buffer2D,
    vga_buffer: &'static mut Buffer2D,
    needs_initial_draw: bool,
}

impl Desktop {
    pub fn new() -> Self {
        // VGA text-mode starts at 0xb8000
        let vga_buffer = unsafe { &mut *(0xb8000 as *mut Buffer2D) };
        // initialize RAM back buffer to spaces
        let back_buffer = [[
            ScreenChar {
                ascii_character: b' ',
                color_code: ColorCode::new(Color::White, DESKTOP_BG),
            };
            BUFFER_WIDTH
        ]; BUFFER_HEIGHT];

        let mut d = Self {
            back_buffer,
            vga_buffer,
            needs_initial_draw: true,
        };
        d.initialize_background();
        d.flush(); // paint the first full frame
        d
    }

    // Fill back_buffer with desktop background
    fn initialize_background(&mut self) {
        for row in 0..BUFFER_HEIGHT {
            for col in 0..BUFFER_WIDTH {
                self.back_buffer[row][col] = ScreenChar {
                    ascii_character: b' ',
                    color_code: ColorCode::new(Color::White, DESKTOP_BG),
                };
            }
        }
        self.needs_initial_draw = false;
    }

    // Compare back_buffer to vga_buffer, only write changed cells
    fn flush(&mut self) {
        for row in 0..BUFFER_HEIGHT {
            for col in 0..BUFFER_WIDTH {
                let new = self.back_buffer[row][col];
                let old = self.vga_buffer[row][col];
                if new != old {
                    // only these writes actually touch VGA RAM
                    self.vga_buffer[row][col] = new;
                }
            }
        }
    }

    pub fn display(&mut self) {
        self.initialize_background();
    }
}

pub fn gui() -> ! {
    // Create windows from the apps folder
    let terminal = crate::apps::terminal::create_window();
    let filemgr = crate::apps::file_manager::create_window();
    let clock = crate::apps::clock::create_window();
    let settings = crate::apps::settings::create_window();

    let mut wm = WindowManager::new();
    wm.add(terminal);
    wm.add(filemgr);
    wm.add(clock);
    wm.add(settings);
    // Focus the first window initially
    wm.focus(0);

    let mut desktop = Desktop::new();
    let mut mouse = Mouse::new();

    // Initial draw: all windows, then taskbar
    for w in wm.windows() {
        w.draw(&mut desktop.back_buffer);
    }
    draw_taskbar(&mut desktop.back_buffer, wm.windows());
    desktop.flush();

    loop {
        // halt until next interrupt (keyboard or timer)
        hlt();

        // Poll mouse
        mouse.poll();
        let (mx, my) = mouse.position();
        let left = mouse.left_pressed();

        // Mouse click: if the left button is pressed and the mouse is over
        // a window's title bar, focus that window.
        if left {
            // Find a window whose title bar (y == y_pos + 1) contains the mouse x
            for i in 0..wm.windows().len() {
                let w = &wm.windows()[i];
                if my == w.y_pos + 1 && mx >= w.x_pos && mx < w.x_pos + w.width {
                    wm.focus(i);
                    break;
                }
            }
            // Drag: while the left button is held, move the focused window
            // so that its top-left corner follows the mouse.
            if let Some(focused) = wm.get_focused_mut() {
                focused.x_pos = mx;
                focused.y_pos = my;
                focused.needs_redraw = true;
            }
        }

        // Keyboard input: route to the focused window
        let mut queue = INPUT_QUEUE.lock();
        let had_input = !queue.is_empty();
        while let Some(ch) = queue.pop_front() {
            if ch == b'\t' {
                // Cycle window focus on Tab
                wm.focus_next();
                continue;
            }
            if let Some(focused) = wm.get_focused_mut() {
                handle_input(focused, ch);
            }
        }
        drop(queue);

        // Redraw all windows and the taskbar
        for w in wm.windows() {
            w.draw(&mut desktop.back_buffer);
        }
        draw_taskbar(&mut desktop.back_buffer, wm.windows());
        desktop.flush();
    }
}

fn handle_input(window: &mut Window, ch: u8) {
    if window.move_mode {
        match ch {
            0x1B => { // Escape key
                window.move_mode = false;
                return;
            },
            b'w' => window.move_window(0, -1),
            b's' => window.move_window(0, 1),
            b'a' => window.move_window(-1, 0),
            b'd' => window.move_window(1, 0),
            b' ' => { // Space key toggles fullscreen
                if window.is_fullscreen {
                    // Restore original size and position
                    window.x_pos = window.original_x;
                    window.y_pos = window.original_y;
                    window.width = window.original_width;
                    window.height = window.original_height;
                    window.is_fullscreen = false;
                    window.needs_desktop_redraw = true;
                    
                    // Reset contents to original size (keep last N lines)
                    let target_lines = window.height - 1;
                    let mut new_contents = alloc::vec![
                        alloc::vec![ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Black)); window.width];
                        target_lines
                    ];
                    
                    // Calculate how many lines we can copy from the end
                    let start_line = window.contents.len().saturating_sub(target_lines);
                    
                    // Copy lines while preserving prompt visibility
                    for (i, row) in window.contents.iter().skip(start_line).enumerate() {
                        let copy_len = row.len().min(window.width);
                        new_contents[i][..copy_len].copy_from_slice(&row[..copy_len]);
                        
                        // Always ensure last line has prompt
                        if i == target_lines - 1 {
                            let prompt = b"> ";
                            for (col, &ch) in prompt.iter().enumerate() {
                                if col < window.width {
                                    new_contents[i][col] = ScreenChar::new(ch, ColorCode::new(Color::White, Color::Black));
                                }
                            }
                        }
                    }
                    
                    window.contents = new_contents;
                    window.current_line = target_lines.saturating_sub(1);
                    window.cursor_pos = 2 + window.input_buffer.len().min(window.width - 2);
                } else {
                    // Save current state
                    window.original_x = window.x_pos;
                    window.original_y = window.y_pos;
                    window.original_width = window.width;
                    window.original_height = window.height;
                    
                    // Enter fullscreen
                    window.x_pos = 0;
                    window.y_pos = 0;
                    window.width = BUFFER_WIDTH;
                    window.height = BUFFER_HEIGHT;
                    window.is_fullscreen = true;
                    
                    // Expand contents while preserving history
                    let mut new_contents = alloc::vec![
                        alloc::vec![ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Black)); BUFFER_WIDTH];
                        BUFFER_HEIGHT - 1
                    ];
                    
                    // Copy existing lines to bottom of new buffer
                    let start_line = new_contents.len().saturating_sub(window.contents.len());
                    for (i, row) in window.contents.iter().enumerate() {
                        let copy_len = row.len().min(BUFFER_WIDTH);
                        new_contents[start_line + i][..copy_len].copy_from_slice(&row[..copy_len]);
                    }
                    
                    window.contents = new_contents;
                    window.current_line = BUFFER_HEIGHT - 2;  // Start at bottom
                }
                window.needs_redraw = true;
            },
            _ => {},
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
                    window.contents[0][i] = ScreenChar::new(ch, ColorCode::new(Color::White, Color::Black));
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
        },
        0x08 => { // Backspace
            if window.cursor_pos > 2 && !window.input_buffer.is_empty() {
                window.input_buffer.pop();
                window.cursor_pos -= 1;
                window.contents[window.current_line][window.cursor_pos] = 
                    ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Black));
            }
        },
        0x09 => { // Tab key
            window.move_mode = true;
            return;
        },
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