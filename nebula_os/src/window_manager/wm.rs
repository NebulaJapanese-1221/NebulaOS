pub fn gui() -> ! {
    let mut wm = WindowManager::new();
    let mut desktop = Desktop::new();

    // Add initial windows
    let terminal = Window::new("Terminal".to_owned(), 5, 2, 65, 18);
    let filemgr = Window::new("File Manager".to_owned(), 5, 20, 60, 12);
    let clock = Window::new("Clock".to_owned(), 5, 32, 50, 6);

    let term_idx = wm.add(terminal);
    let fmgr_idx = wm.add(filemgr);
    let clk_idx = wm.add(clock);

    // Set focus to terminal initially
    wm.focus(term_idx);

    // initial draw already done by Desktop::new()
    if let Some(focused) = wm.get_focused() {
        focused.draw(&mut desktop.back_buffer);
    }
    desktop.flush();

    let mut last_update = Instant::now();
    loop {
        // halt until next interrupt (keyboard or timer)
        hlt();

        // Poll mouse
        let mut mouse_x = 0;
        let mut mouse_y = 0;
        let mut mouse_button = false;
        // Simple PS/2 mouse polling (command 0xD6 to enable, then read data)
        unsafe {
            let mut cmd_port = core::instructions::port::Port::new(0x64);
            let mut data_port = core::instructions::port::Port::new(0x60);
            // Enable mouse (command 0xD6)
            cmd_port.write(0xD4);
            data_port.write(0xD6);
            // Read acknowledge
            cmd_port.read();
            // Enable mouse (3-byte packet mode)
            cmd_port.write(0xD4);
            data_port.write(0xD6);
            cmd_port.read();
            // Mouse data port
            data_port.write(0xF4);
            cmd_port.read();
            // Read mouse data (if available)
            if let Ok(data) = data_port.read() {
                mouse_x = (data & 0x0F) * 2;  // X movement
                mouse_y = (data & 0xF0) >> 4;  // Y movement (inverted)
                // Clamp to screen bounds
                if mouse_x > 0 {
                    mouse_x = mouse_x.min(BUFFER_WIDTH - 1);
                }
                if mouse_y > 0 {
                    mouse_y = mouse_y.min(BUFFER_HEIGHT - 1);
                }
            }
        }
        wm.set_mouse_positions(mouse_x, mouse_y);
        // Check left button (bit 3 of data byte)
        let mut cmd_port = core::instructions::port::Port::new(0x64);
        let mut data_port = core::instructions::port::Port::new(0x60);
        cmd_port.write(0xD4);
        data_port.write(0xD6);
        cmd_port.read();
        cmd_port.write(0xD4);
        data_port.write(0xD6);
        cmd_port.read();
        data_port.write(0xF4);
        cmd_port.read();
        if let Ok(data) = data_port.read() {
            if data & 0x08 != 0 {
                mouse_button = true;
            }
        }
        wm.set_mouse_button(mouse_button);

        // Check if any window was clicked
        if mouse_button {
            if let Some(focused) = wm.get_focused() {
                let win_x = focused.x_pos;
                let win_y = focused.y_pos;
                let win_w = focused.width;
                let win_h = focused.height;
                // Check if click is on title bar (y == win_y + 1) and within window bounds
                if mouse_y == win_y + 1 && mouse_x >= win_x && mouse_x < win_x + win_w {
                    // Focus this window
                    wm.focus(wm.windows.iter().position(|w| w.name == focused.name).unwrap_or(0));
                }
                // Check if click is on close button (X) at title bar right
                if mouse_y == win_y + 1 && mouse_x >= win_x + win_w - 2 && mouse_x < win_x + win_w - 1 {
                    // Close window
                    wm.close(wm.windows.iter().position(|w| w.name == focused.name).unwrap());
                }
            }
        }

        let mut queue = INPUT_QUEUE.lock();
        let had_input = !queue.is_empty();
        while let Some(ch) = queue.pop_front() {
            if let Some(focused) = wm.get_focused() {
                handle_input(focused, ch);
            }
        }
        drop(queue);

        // Update window positions if dragged
        if wm.mouse_button_down {
            if let Some(focused) = wm.get_focused() {
                let old_x = focused.x_pos;
                let old_y = focused.y_pos;
                focused.x_pos = wm.mouse_x;
                focused.y_pos = wm.mouse_y;
                if old_x != focused.x_pos || old_y != focused.y_pos {
                    focused.needs_redraw = true;
                }
            }
        }

        // Update clock window time display periodically
        if last_update.elapsed() >= Duration::from_secs(1) {
            if let Some(focused) = wm.get_focused() {
                if focused.name == "Clock" {
                    let time_sec = (realtime() % 60.0) as u64;
                    let minutes = ((realtime() / 60.0) % 60.0) as u64;
                    let hours = ((realtime() / 3600.0) % 24.0) as u64;
                    let time_str = format!("{:02}:{:02}:{:02}", hours, minutes, time_sec);
                    // Clear previous time display
                    let old_contents = &focused.contents;
                    focused.contents = vec![
                        vec![ScreenChar::new(b' ', ColorCode::new(Color::White, Color::Black)); focused.width];
                        focused.height - 1
                    ];
                    // Add time display
                    let time_bytes = time_str.as_bytes();
                    for (i, &ch) in time_bytes.iter().enumerate() {
                        if i < focused.width {
                            focused.contents[0][i] = ScreenChar::new(ch, ColorCode::new(Color::White, Color::Black));
                        }
                    }
                    // Add prompt
                    let prompt = b"> ";
                    for (i, &ch) in prompt.iter().enumerate() {
                        if i < focused.width {
                            focused.contents[0][i] = ScreenChar::new(ch, ColorCode::new(Color::White, Color::Black));
                        }
                    }
                    focused.needs_redraw = true;
                }
            }
            last_update = Instant::now();
        }

        if had_input || desktop.needs_initial_draw {
            // if desktop needs full redraw (e.g. on exit fullscreen), repaint background
            if desktop.needs_initial_draw {
                desktop.initialize_background();
                desktop.needs_initial_draw = false;
            }

            // render focused window into back_buffer
            if let Some(focused) = wm.get_focused() {
                focused.draw(&mut desktop.back_buffer);
            }

            // draw taskbar at bottom (y = BUFFER_HEIGHT - 1)
            let taskbar_y = BUFFER_HEIGHT - 1;
            for (i, window) in wm.windows.iter().enumerate() {
                let name = &window.name;
                let name_bytes = name.as_bytes();
                let name_len = name_bytes.len().min(10); // truncate to fit
                let start_x = i * 12; // spacing
                for j in 0..name_len {
                    let col = start_x + j;
                    if col < BUFFER_WIDTH {
                        let ch = if j < name_len {
                            name_bytes[j];
                        } else {
                            b' '
                        };
                        let color = if i == wm.focus_idx {
                            ColorCode::new(Color::White, Color::Black)
                        } else {
                            ColorCode::new(Color::White, Color::Blue)
                        };
                        desktop.back_buffer[taskbar_y][col] = ScreenChar {
                            ascii_character: ch,
                            color_code,
                        };
                }}
            }

            // push only diffs to VGA
            desktop.flush();

            desktop.needs_initial_draw = false;
        }
    }
}