use core::ptr;

use alloc::vec;
use font8x8::{UnicodeFonts, BASIC_FONTS};
use multiboot2::{BootInformation, BootInformationHeader, FramebufferType};

use crate::vga::Color;

#[derive(Clone, Copy)]
pub enum AppIcon {
    Terminal,
    Files,
    Clock,
    Settings,
    Partitions,
    Browser,
}

pub struct Framebuffer {
    address: *mut u8,
    width: usize,
    height: usize,
    pitch: usize,
    bytes_per_pixel: usize,
    bits_per_pixel: u8,
    back_buffer: alloc::vec::Vec<u8>,
    red: ColorField,
    green: ColorField,
    blue: ColorField,
}

#[derive(Clone, Copy)]
struct ColorField {
    position: u8,
    size: u8,
}

impl Framebuffer {
    pub fn from_multiboot(boot_info_address: u64) -> Result<Self, &'static str> {
        let boot_info_ptr = usize::try_from(boot_info_address)
            .map_err(|_| "Multiboot information address is not representable")?
            as *const BootInformationHeader;
        let boot_info = unsafe { BootInformation::load(boot_info_ptr) }
            .map_err(|_| "Multiboot information is invalid")?;
        let tag = boot_info
            .framebuffer_tag()
            .ok_or("GRUB did not provide a framebuffer")?
            .map_err(|_| "GRUB provided an unknown framebuffer type")?;

        let (red, green, blue) = match tag
            .buffer_type()
            .map_err(|_| "GRUB provided an unknown framebuffer type")?
        {
            FramebufferType::RGB { red, green, blue } => (
                ColorField {
                    position: red.position,
                    size: red.size,
                },
                ColorField {
                    position: green.position,
                    size: green.size,
                },
                ColorField {
                    position: blue.position,
                    size: blue.size,
                },
            ),
            _ => return Err("Only RGB framebuffers are supported"),
        };

        let bits_per_pixel = tag.bpp();
        if bits_per_pixel != 24 && bits_per_pixel != 32 {
            return Err("Framebuffer must use 24-bit or 32-bit RGB pixels");
        }
        for field in [red, green, blue] {
            if field.size == 0 || field.size > 8 || field.position + field.size > bits_per_pixel {
                return Err("Framebuffer has an unsupported RGB channel layout");
            }
        }

        let width = usize::try_from(tag.width()).map_err(|_| "Framebuffer width is invalid")?;
        let height = usize::try_from(tag.height()).map_err(|_| "Framebuffer height is invalid")?;
        let pitch = usize::try_from(tag.pitch()).map_err(|_| "Framebuffer pitch is invalid")?;
        let bytes_per_pixel = usize::from(bits_per_pixel).div_ceil(8);
        let minimum_pitch = width
            .checked_mul(bytes_per_pixel)
            .ok_or("Framebuffer dimensions overflow")?;
        if width == 0 || height == 0 || pitch < minimum_pitch {
            return Err("Framebuffer dimensions or pitch are invalid");
        }
        let framebuffer_size = pitch
            .checked_mul(height)
            .ok_or("Framebuffer dimensions overflow")?;
        if bits_per_pixel == 32 && (tag.address() % 4 != 0 || pitch % 4 != 0) {
            return Err("32-bit framebuffer is not word-aligned");
        }
        let address_end = tag
            .address()
            .checked_add(framebuffer_size as u64)
            .ok_or("Framebuffer address overflows")?;
        if tag.address() >= crate::memory::MAX_PHYSICAL_ADDRESS
            || address_end > crate::memory::MAX_PHYSICAL_ADDRESS
        {
            return Err("Framebuffer is outside the kernel's mapped physical address range");
        }

        Ok(Self {
            address: crate::memory::phys_to_virt(x86_64::PhysAddr::new(tag.address())).as_mut_ptr(),
            width,
            height,
            pitch,
            bytes_per_pixel,
            bits_per_pixel,
            back_buffer: vec![0; framebuffer_size],
            red,
            green,
            blue,
        })
    }

    pub const fn width(&self) -> usize {
        self.width
    }

    pub const fn height(&self) -> usize {
        self.height
    }

    pub const fn bits_per_pixel(&self) -> u8 {
        self.bits_per_pixel
    }

    pub fn clear(&mut self, color: [u8; 3]) {
        self.fill_rect(0, 0, self.width, self.height, color);
    }

    pub fn present(&mut self) {
        unsafe {
            ptr::copy_nonoverlapping(
                self.back_buffer.as_ptr(),
                self.address,
                self.back_buffer.len(),
            );
        }
    }

    pub fn draw_wallpaper(&mut self, aurora: bool) {
        for y in 0..self.height {
            let shade = (y * 30 / self.height) as u8;
            let color = if aurora {
                [8 + shade / 3, 10 + shade / 2, 35 + shade]
            } else {
                [5 + shade / 3, 13 + shade / 2, 38 + shade]
            };
            self.fill_rect(0, y, self.width, 1, color);
        }

        let accent = if aurora { [72, 48, 142] } else { [27, 59, 107] };
        let center_x = self.width * 3 / 4;
        let center_y = self.height * 2 / 5;
        let planet_radius = self.height.min(self.width) / 7;
        self.fill_circle(
            center_x,
            center_y,
            planet_radius,
            if aurora { [20, 18, 64] } else { [11, 27, 66] },
        );
        self.draw_circle(center_x, center_y, planet_radius, accent);

        let band_color = if aurora { [34, 58, 112] } else { [16, 43, 91] };
        for x in 0..self.width {
            let wave = (x * 9 / self.width) % 17;
            let band_y = self.height * 3 / 4 + wave * self.height / 140;
            self.fill_rect(x, band_y, 1, 2, band_color);
        }

        const STARS: [(u16, u16); 24] = [
            (42, 70),
            (115, 218),
            (182, 91),
            (231, 360),
            (298, 144),
            (346, 65),
            (391, 272),
            (448, 118),
            (487, 405),
            (534, 187),
            (577, 66),
            (614, 324),
            (655, 208),
            (701, 84),
            (742, 385),
            (789, 164),
            (824, 62),
            (861, 282),
            (903, 112),
            (947, 352),
            (121, 473),
            (313, 521),
            (718, 536),
            (927, 487),
        ];
        for (index, (star_x, star_y)) in STARS.iter().enumerate() {
            let x = usize::from(*star_x) * self.width / 1000;
            let y = usize::from(*star_y) * self.height / 600;
            let color = if index % 4 == 0 {
                [180, 213, 255]
            } else {
                [97, 136, 190]
            };
            self.put_pixel(x, y, color);
            if index % 5 == 0 {
                self.put_pixel(x + 1, y, color);
                self.put_pixel(x, y + 1, color);
            }
        }
    }

    pub fn draw_boot_screen(&mut self, status: &str, progress: u8) {
        self.draw_wallpaper(false);

        let panel_width = self.width.saturating_sub(48).min(560);
        let panel_height = self.height.saturating_sub(72).min(260);
        let panel_x = self.width.saturating_sub(panel_width) / 2;
        let panel_y = self.height.saturating_sub(panel_height) / 2;
        self.fill_rect(panel_x, panel_y, panel_width, panel_height, [46, 73, 126]);
        self.fill_rect(
            panel_x + 2,
            panel_y + 2,
            panel_width.saturating_sub(4),
            panel_height.saturating_sub(4),
            [7, 13, 31],
        );
        self.fill_rect(
            panel_x + 2,
            panel_y + 2,
            panel_width.saturating_sub(4),
            4,
            [93, 143, 235],
        );

        let logo_x = panel_x + 66;
        let logo_y = panel_y + panel_height / 2;
        let logo_radius = (panel_height / 7).clamp(16, 34);
        self.fill_circle(logo_x, logo_y, logo_radius, [15, 28, 65]);
        self.draw_circle(logo_x, logo_y, logo_radius, [119, 171, 255]);
        self.draw_line(
            logo_x.saturating_sub(12),
            logo_y + 12,
            logo_x + 12,
            logo_y.saturating_sub(12),
            [126, 232, 224],
        );
        self.draw_line(
            logo_x.saturating_sub(10),
            logo_y + 4,
            logo_x + 8,
            logo_y + 4,
            [180, 204, 255],
        );

        let title_x = panel_x + 122;
        let title_y = panel_y + panel_height / 3;
        self.draw_boot_text(title_x, title_y, "NebulaOS", [234, 242, 255], 2);
        self.draw_boot_text(
            title_x,
            title_y + 42,
            "Starting your graphical desktop",
            [150, 183, 236],
            1,
        );
        self.draw_boot_text(
            panel_x + 32,
            panel_y + panel_height * 2 / 3,
            status,
            [220, 231, 250],
            1,
        );

        let bar_x = panel_x + 32;
        let bar_y = panel_y + panel_height.saturating_sub(48);
        let bar_width = panel_width.saturating_sub(64);
        self.fill_rect(bar_x, bar_y, bar_width, 12, [29, 43, 73]);
        self.fill_rect(
            bar_x,
            bar_y,
            bar_width * usize::from(progress.min(100)) / 100,
            12,
            [92, 187, 230],
        );
        self.fill_rect(bar_x, bar_y, bar_width, 1, [104, 130, 181]);
        self.fill_rect(bar_x, bar_y + 11, bar_width, 1, [104, 130, 181]);
        self.present();
    }

    pub fn draw_app_icon(&mut self, x: usize, y: usize, icon: AppIcon) {
        self.fill_rect(x + 3, y + 4, 36, 36, [3, 8, 24]);

        match icon {
            AppIcon::Terminal => {
                self.fill_rect(x, y, 36, 36, [61, 94, 173]);
                self.fill_rect(x + 4, y + 7, 28, 23, [10, 18, 35]);
                self.fill_rect(x + 4, y + 5, 28, 3, [122, 160, 237]);
                self.draw_line(x + 9, y + 15, x + 14, y + 19, [104, 244, 184]);
                self.draw_line(x + 14, y + 19, x + 9, y + 23, [104, 244, 184]);
                self.fill_rect(x + 17, y + 22, 8, 2, [104, 244, 184]);
            }
            AppIcon::Files => {
                self.fill_rect(x, y, 36, 36, [37, 81, 119]);
                self.fill_rect(x + 5, y + 10, 26, 19, [239, 181, 70]);
                self.fill_rect(x + 5, y + 7, 13, 6, [255, 213, 104]);
                self.fill_rect(x + 8, y + 15, 20, 11, [250, 204, 97]);
                self.fill_rect(x + 11, y + 18, 14, 2, [255, 239, 184]);
                self.fill_rect(x + 11, y + 22, 10, 2, [255, 239, 184]);
            }
            AppIcon::Clock => {
                self.fill_rect(x, y, 36, 36, [31, 113, 137]);
                self.fill_circle(x + 18, y + 18, 13, [232, 246, 250]);
                self.draw_circle(x + 18, y + 18, 13, [140, 225, 231]);
                self.draw_line(x + 18, y + 18, x + 18, y + 9, [26, 65, 93]);
                self.draw_line(x + 18, y + 18, x + 25, y + 21, [26, 65, 93]);
                self.fill_rect(x + 16, y + 16, 4, 4, [40, 97, 126]);
            }
            AppIcon::Settings => {
                self.fill_rect(x, y, 36, 36, [105, 76, 161]);
                let gear = [221, 213, 255];
                self.fill_rect(x + 16, y + 5, 4, 26, gear);
                self.fill_rect(x + 5, y + 16, 26, 4, gear);
                self.fill_rect(x + 8, y + 8, 5, 5, gear);
                self.fill_rect(x + 23, y + 8, 5, 5, gear);
                self.fill_rect(x + 8, y + 23, 5, 5, gear);
                self.fill_rect(x + 23, y + 23, 5, 5, gear);
                self.fill_circle(x + 18, y + 18, 6, [78, 54, 129]);
                self.fill_circle(x + 18, y + 18, 2, [245, 239, 255]);
            }
            AppIcon::Partitions => {
                self.fill_rect(x, y, 36, 36, [33, 75, 96]);
                self.fill_rect(x + 6, y + 7, 24, 22, [189, 217, 226]);
                self.fill_rect(x + 9, y + 10, 18, 4, [43, 107, 133]);
                self.fill_rect(x + 9, y + 17, 18, 3, [67, 144, 166]);
                self.fill_rect(x + 9, y + 23, 18, 3, [96, 167, 178]);
            }
            AppIcon::Browser => {
                self.fill_rect(x, y, 36, 36, [23, 85, 142]);
                self.fill_circle(x + 18, y + 18, 13, [219, 241, 255]);
                self.draw_circle(x + 18, y + 18, 13, [73, 177, 231]);
                self.draw_line(x + 6, y + 18, x + 30, y + 18, [48, 111, 164]);
                self.draw_line(x + 18, y + 6, x + 18, y + 30, [48, 111, 164]);
                self.draw_circle(x + 18, y + 18, 7, [48, 111, 164]);
            }
        }
    }

    pub fn fill_rect(&mut self, x: usize, y: usize, width: usize, height: usize, color: [u8; 3]) {
        let right = x.saturating_add(width).min(self.width);
        let bottom = y.saturating_add(height).min(self.height);
        let left = x.min(self.width);
        let top = y.min(self.height);
        for row in top..bottom {
            for column in left..right {
                self.put_pixel(column, row, color);
            }
        }
    }

    pub fn draw_text(&mut self, x: usize, y: usize, text: &str, color: [u8; 3]) {
        let mut cursor_x = x;
        for character in text.bytes() {
            if cursor_x.saturating_add(8) > self.width {
                break;
            }
            let Some(glyph) = BASIC_FONTS.get(character as char) else {
                cursor_x += 9;
                continue;
            };
            for (row, bits) in glyph.iter().enumerate() {
                for column in 0..8 {
                    if bits & (1 << column) != 0 {
                        self.put_pixel(cursor_x + column, y + row, color);
                    }
                }
            }
            cursor_x += 9;
        }
    }

    pub fn draw_cell(
        &mut self,
        column: usize,
        row: usize,
        character: u8,
        foreground: Color,
        background: Color,
        transparent_background: bool,
        columns: usize,
        rows: usize,
    ) {
        let x0 = column * self.width / columns;
        let x1 = (column + 1) * self.width / columns;
        let y0 = row * self.height / rows;
        let y1 = (row + 1) * self.height / rows;
        let cell_width = x1 - x0;
        let cell_height = y1 - y0;

        if !transparent_background {
            self.fill_rect(x0, y0, cell_width, cell_height, color_rgb(background));
        }

        let character = if character.is_ascii_graphic() || character == b' ' {
            character as char
        } else {
            '?'
        };
        let Some(glyph) = BASIC_FONTS.get(character) else {
            return;
        };

        let glyph_width = 8;
        let glyph_height = 16;
        let text_x = x0 + cell_width.saturating_sub(glyph_width) / 2;
        let text_y = y0 + cell_height.saturating_sub(glyph_height) / 2;
        let foreground = color_rgb(foreground);
        for (glyph_row, bits) in glyph.iter().enumerate() {
            for glyph_column in 0..8 {
                if bits & (1 << glyph_column) != 0 {
                    let pixel_x = text_x + glyph_column;
                    let pixel_y = text_y + glyph_row * 2;
                    self.put_pixel(pixel_x, pixel_y, foreground);
                    self.put_pixel(pixel_x, pixel_y + 1, foreground);
                }
            }
        }
    }

    pub fn draw_cursor(&mut self, x: usize, y: usize) {
        const CURSOR: [&str; 16] = [
            "X",
            "XX",
            "X.X",
            "X..X",
            "X...X",
            "X....X",
            "X.....X",
            "X......X",
            "X.......X",
            "X........X",
            "X.....XXXXX",
            "X..X..X",
            "X.X X..X",
            "XX  X..X",
            "X    X..X",
            "     XX",
        ];
        for (row, line) in CURSOR.iter().enumerate() {
            for (column, pixel) in line.bytes().enumerate() {
                let color = match pixel {
                    b'X' => [255, 255, 255],
                    b'.' => [15, 23, 42],
                    _ => continue,
                };
                self.put_pixel(x + column, y + row, color);
            }
        }
    }

    pub fn draw_window_chrome(
        &mut self,
        column: usize,
        row: usize,
        columns: usize,
        rows: usize,
        focused: bool,
        grid_columns: usize,
        grid_rows: usize,
    ) {
        if columns == 0 || rows == 0 || grid_columns == 0 || grid_rows == 0 {
            return;
        }
        let left = column * self.width / grid_columns;
        let top = row * self.height / grid_rows;
        let right = (column + columns) * self.width / grid_columns;
        let bottom = (row + rows) * self.height / grid_rows;
        let width = right.saturating_sub(left);
        let height = bottom.saturating_sub(top);
        if width < 8 || height < 8 {
            return;
        }

        self.fill_rect(right, top + 4, 4, height.saturating_sub(4), [2, 5, 16]);
        self.fill_rect(left + 4, bottom, width.saturating_sub(4), 4, [2, 5, 16]);
        let border = if focused {
            [105, 160, 255]
        } else {
            [65, 82, 119]
        };
        let title = if focused { [35, 61, 112] } else { [37, 44, 62] };
        self.fill_rect(left, top, width, 2, border);
        self.fill_rect(left, top + 2, 2, height.saturating_sub(4), border);
        self.fill_rect(
            left + width - 2,
            top + 2,
            2,
            height.saturating_sub(4),
            border,
        );
        self.fill_rect(left, top + height - 2, width, 2, border);
        self.fill_rect(left + 2, top + 2, width.saturating_sub(4), 2, title);

        let cell_height = self.height / grid_rows;
        let controls_width = columns.min(6);
        let controls_start = columns - controls_width;
        let radius = (cell_height / 4).clamp(5, 7);
        for (index, color) in [[242, 184, 75], [87, 205, 142], [244, 100, 112]]
            .iter()
            .enumerate()
        {
            let first_column = controls_start + index * controls_width / 3;
            let end_column = controls_start + (index + 1) * controls_width / 3;
            let first_x = first_column * self.width / grid_columns;
            let end_x = end_column * self.width / grid_columns;
            let center_x = (first_x + end_x) / 2;
            let center_y = top + cell_height / 2;
            self.fill_circle(center_x, center_y, radius, *color);
            let mark = [24, 30, 45];
            match index {
                0 => self.draw_line(
                    center_x.saturating_sub(radius / 2),
                    center_y,
                    center_x + radius / 2,
                    center_y,
                    mark,
                ),
                1 => {
                    let size = radius.max(2);
                    self.fill_rect(center_x - size, center_y - size, size * 2 + 1, 1, mark);
                    self.fill_rect(center_x - size, center_y + size, size * 2 + 1, 1, mark);
                    self.fill_rect(center_x - size, center_y - size, 1, size * 2 + 1, mark);
                    self.fill_rect(center_x + size, center_y - size, 1, size * 2 + 1, mark);
                }
                _ => {
                    self.draw_line(
                        center_x.saturating_sub(radius / 2),
                        center_y.saturating_sub(radius / 2),
                        center_x + radius / 2,
                        center_y + radius / 2,
                        mark,
                    );
                    self.draw_line(
                        center_x.saturating_sub(radius / 2),
                        center_y + radius / 2,
                        center_x + radius / 2,
                        center_y.saturating_sub(radius / 2),
                        mark,
                    );
                }
            }
        }
    }

    fn put_pixel(&mut self, x: usize, y: usize, color: [u8; 3]) {
        if x >= self.width || y >= self.height {
            return;
        }

        let offset = y * self.pitch + x * self.bytes_per_pixel;
        let value = channel_value(color[0], self.red)
            | channel_value(color[1], self.green)
            | channel_value(color[2], self.blue);
        for byte in 0..self.bytes_per_pixel {
            self.back_buffer[offset + byte] = (value >> (byte * 8)) as u8;
        }
    }

    fn fill_circle(&mut self, center_x: usize, center_y: usize, radius: usize, color: [u8; 3]) {
        let radius_squared = (radius * radius) as isize;
        for dy in -(radius as isize)..=radius as isize {
            for dx in -(radius as isize)..=radius as isize {
                if dx * dx + dy * dy <= radius_squared {
                    self.put_pixel(
                        center_x.saturating_add_signed(dx),
                        center_y.saturating_add_signed(dy),
                        color,
                    );
                }
            }
        }
    }

    fn draw_circle(&mut self, center_x: usize, center_y: usize, radius: usize, color: [u8; 3]) {
        if radius == 0 {
            self.put_pixel(center_x, center_y, color);
            return;
        }
        let outer = (radius * radius) as isize;
        let inner_radius = radius.saturating_sub(1);
        let inner = (inner_radius * inner_radius) as isize;
        for dy in -(radius as isize)..=radius as isize {
            for dx in -(radius as isize)..=radius as isize {
                let distance = dx * dx + dy * dy;
                if distance <= outer && distance >= inner {
                    self.put_pixel(
                        center_x.saturating_add_signed(dx),
                        center_y.saturating_add_signed(dy),
                        color,
                    );
                }
            }
        }
    }

    fn draw_line(&mut self, x0: usize, y0: usize, x1: usize, y1: usize, color: [u8; 3]) {
        let (mut x0, mut y0) = (x0 as isize, y0 as isize);
        let (x1, y1) = (x1 as isize, y1 as isize);
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut error = dx + dy;
        loop {
            if x0 >= 0 && y0 >= 0 {
                self.put_pixel(x0 as usize, y0 as usize, color);
            }
            if x0 == x1 && y0 == y1 {
                break;
            }
            let doubled_error = 2 * error;
            if doubled_error >= dy {
                error += dy;
                x0 += sx;
            }
            if doubled_error <= dx {
                error += dx;
                y0 += sy;
            }
        }
    }

    fn draw_boot_text(&mut self, x: usize, y: usize, text: &str, color: [u8; 3], scale: usize) {
        let mut cursor_x = x;
        for character in text.bytes() {
            let Some(glyph) = BASIC_FONTS.get(character as char) else {
                cursor_x += 8 * scale;
                continue;
            };
            for (row, bits) in glyph.iter().enumerate() {
                for column in 0..8 {
                    if bits & (1 << column) != 0 {
                        self.fill_rect(
                            cursor_x + column * scale,
                            y + row * scale,
                            scale,
                            scale,
                            color,
                        );
                    }
                }
            }
            cursor_x += 8 * scale + scale;
        }
    }
}

fn channel_value(value: u8, field: ColorField) -> u32 {
    let max_value = (1u32 << field.size) - 1;
    let scaled = (u32::from(value) * max_value + 127) / 255;
    scaled << field.position
}

fn color_rgb(color: Color) -> [u8; 3] {
    const PALETTE: [[u8; 3]; 16] = [
        [0, 0, 0],
        [0, 0, 170],
        [0, 170, 0],
        [0, 170, 170],
        [170, 0, 0],
        [170, 0, 170],
        [170, 85, 0],
        [170, 170, 170],
        [85, 85, 85],
        [85, 85, 255],
        [85, 255, 85],
        [85, 255, 255],
        [255, 85, 85],
        [255, 85, 255],
        [255, 255, 85],
        [255, 255, 255],
    ];
    PALETTE[color as usize]
}
