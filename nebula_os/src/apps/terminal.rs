use crate::vga::{Color, ColorCode, ScreenChar, BUFFER_HEIGHT, BUFFER_WIDTH};
use crate::nebula_fs::zfs::{Dir, FileType, File};
use crate::window_manager::wm::Window;
use alloc::vec::Vec;
use alloc::borrow::ToOwned;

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
                if cmd == "snap" {
                    if let Some(dir) = parts.get(1) {
                        match *dir {
                            "left" => {
                                window.x_pos = 0;
                                window.y_pos = 0;
                                window.width = BUFFER_WIDTH / 2;
                                window.height = BUFFER_HEIGHT;
                            }
                            "right" => {
                                window.x_pos = BUFFER_WIDTH / 2;
                                window.y_pos = 0;
                                window.width = BUFFER_WIDTH / 2;
                                window.height = BUFFER_HEIGHT;
                            }
                            "up" => {
                                window.x_pos = 0;
                                window.y_pos = 0;
                                window.width = BUFFER_WIDTH;
                                window.height = BUFFER_HEIGHT / 2;
                            }
                            "down" => {
                                window.x_pos = 0;
                                window.y_pos = BUFFER_HEIGHT / 2;
                                window.width = BUFFER_WIDTH;
                                window.height = BUFFER_HEIGHT / 2;
                            }
                            _ => {}
                        }
                        window.needs_redraw = true;
                    }
                    add_new_line(window);
                    window.input_buffer.clear();
                    window.cursor_pos = 2;
                    return;
                } else if cmd == "crfile" {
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
                 list     | list files in root\n\
                 neofetch | to flex that you use NebulaOS btw\n\
                 read     | read file\n\
                 reboot   | restart system\n\
                 shutdown | power off system\n\
                 version  | shows OS version\n\
                 [TAB]    | enter move mode (move with WASD)\n\
                 [SPACE]  | toggle fullscreen
                 snap left/right/up/down | snap window to half the screen"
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
pub fn create_window() -> Window {
    let mut window = Window::new("Terminal".to_owned(), 5, 2, 65, 18);
    for (row, (text, color)) in [
        ("NebulaOS Terminal", Color::LightCyan),
        ("Type help to see available commands.", Color::LightGray),
        ("> ", Color::White),
    ]
    .iter()
    .enumerate()
    {
        for (column, character) in text.bytes().take(window.width).enumerate() {
            window.contents[row][column] =
                ScreenChar::new(character, ColorCode::new(*color, Color::Black));
        }
    }
    window.current_line = 2;
    window.cursor_pos = 2;
    window
}
