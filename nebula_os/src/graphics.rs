use core::ptr;

use font8x8::{BASIC_FONTS, UnicodeFonts};
use multiboot2::{BootInformation, BootInformationHeader, FramebufferType};

use crate::vga::Color;

const MAX_PHYSICAL_ADDRESS: u64 = 1 << 32;

pub struct Framebuffer {
    address: *mut u8,
    width: usize,
    height: usize,
    pitch: usize,
    bytes_per_pixel: usize,
    bits_per_pixel: u8,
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
        let address_end = tag
            .address()
            .checked_add(framebuffer_size as u64)
            .ok_or("Framebuffer address overflows")?;
        if tag.address() >= MAX_PHYSICAL_ADDRESS || address_end > MAX_PHYSICAL_ADDRESS {
            return Err("Framebuffer is outside the kernel's mapped physical address range");
        }

        Ok(Self {
            address: tag.address() as *mut u8,
            width,
            height,
            pitch,
            bytes_per_pixel,
            bits_per_pixel,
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
            self.fill_rect(
                x0,
                y0,
                cell_width,
                cell_height,
                color_rgb(background),
            );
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

    fn put_pixel(&mut self, x: usize, y: usize, color: [u8; 3]) {
        if x >= self.width || y >= self.height {
            return;
        }

        let pixel = self.address.wrapping_add(y * self.pitch + x * self.bytes_per_pixel);
        let value = channel_value(color[0], self.red)
            | channel_value(color[1], self.green)
            | channel_value(color[2], self.blue);
        if self.bits_per_pixel == 32 {
            unsafe {
                ptr::write_volatile(pixel.cast::<u32>(), value);
            }
        } else {
            for byte in 0..self.bytes_per_pixel {
                unsafe {
                    ptr::write_volatile(pixel.add(byte), (value >> (byte * 8)) as u8);
                }
            }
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
