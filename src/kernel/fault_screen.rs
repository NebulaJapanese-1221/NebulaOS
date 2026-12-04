use core::ptr;
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering};

use super::boot_info::FramebufferInfo;

static FRONTBUFFER: AtomicU64 = AtomicU64::new(0);
static WIDTH: AtomicU32 = AtomicU32::new(0);
static HEIGHT: AtomicU32 = AtomicU32::new(0);
static PITCH: AtomicU32 = AtomicU32::new(0);
static BPP: AtomicU8 = AtomicU8::new(0);
static RED_SHIFT: AtomicU8 = AtomicU8::new(0);
static RED_WIDTH: AtomicU8 = AtomicU8::new(0);
static GREEN_SHIFT: AtomicU8 = AtomicU8::new(0);
static GREEN_WIDTH: AtomicU8 = AtomicU8::new(0);
static BLUE_SHIFT: AtomicU8 = AtomicU8::new(0);
static BLUE_WIDTH: AtomicU8 = AtomicU8::new(0);

pub fn register(info: FramebufferInfo) {
    RED_SHIFT.store(info.red.shift, Ordering::Relaxed);
    RED_WIDTH.store(info.red.width, Ordering::Relaxed);
    GREEN_SHIFT.store(info.green.shift, Ordering::Relaxed);
    GREEN_WIDTH.store(info.green.width, Ordering::Relaxed);
    BLUE_SHIFT.store(info.blue.shift, Ordering::Relaxed);
    BLUE_WIDTH.store(info.blue.width, Ordering::Relaxed);
    PITCH.store(info.pitch, Ordering::Relaxed);
    BPP.store(info.bits_per_pixel, Ordering::Relaxed);
    WIDTH.store(info.width, Ordering::Relaxed);
    HEIGHT.store(info.height, Ordering::Relaxed);
    FRONTBUFFER.store(info.address, Ordering::Release);
}

pub fn render(vector: u64, error: u64, rip: u64, fault_address: u64) {
    let front = FRONTBUFFER.load(Ordering::Acquire) as *mut u8;
    if front.is_null() {
        render_vga(vector, error, rip, fault_address);
        return;
    }

    let width = WIDTH.load(Ordering::Relaxed);
    let height = HEIGHT.load(Ordering::Relaxed);
    let pitch = PITCH.load(Ordering::Relaxed) as usize;
    let bytes_per_pixel = (BPP.load(Ordering::Relaxed) / 8) as usize;
    if width == 0 || height == 0 || (bytes_per_pixel != 3 && bytes_per_pixel != 4) {
        render_vga(vector, error, rip, fault_address);
        return;
    }

    fill(front, width, height, pitch, bytes_per_pixel, 0x101619);
    fill_rect(front, width, height, pitch, bytes_per_pixel, 0, 0, width, 16, 0xE2A642);
    let card_width = width.min(560);
    let card_x = width.saturating_sub(card_width) / 2;
    let card_y = height.saturating_sub(230) / 2;
    fill_rect(front, width, height, pitch, bytes_per_pixel, card_x + 6, card_y + 7, card_width, 230, 0x080B0D);
    fill_rect(front, width, height, pitch, bytes_per_pixel, card_x, card_y, card_width, 230, 0x252D30);
    fill_rect(front, width, height, pitch, bytes_per_pixel, card_x, card_y, 5, 230, 0xE2A642);

    let text_x = card_x + 30;
    draw_text(front, width, height, pitch, bytes_per_pixel, text_x, card_y + 24, b"NEBULAOS KERNEL FAULT", 0xF5F3EA);
    fill_rect(front, width, height, pitch, bytes_per_pixel, text_x, card_y + 49, card_width - 60, 1, 0x59666A);
    draw_hex_row(front, width, height, pitch, bytes_per_pixel, text_x, card_y + 68, b"VECTOR", vector);
    draw_hex_row(front, width, height, pitch, bytes_per_pixel, text_x, card_y + 94, b"ERROR", error);
    draw_hex_row(front, width, height, pitch, bytes_per_pixel, text_x, card_y + 120, b"RIP", rip);
    if vector == 14 {
        draw_hex_row(front, width, height, pitch, bytes_per_pixel, text_x, card_y + 146, b"CR2", fault_address);
    }
    fill_rect(front, width, height, pitch, bytes_per_pixel, text_x, card_y + 178, card_width - 60, 1, 0x59666A);
    draw_text(front, width, height, pitch, bytes_per_pixel, text_x, card_y + 195, b"SYSTEM HALTED - SEE SERIAL LOG", 0xE2A642);
    let mut recent = [0u8; 42];
    let recent_len = super::log::snapshot(&mut recent);
    draw_text(front, width, height, pitch, bytes_per_pixel, text_x, card_y + 214, &recent[..recent_len], 0xA9B6B8);
}

fn draw_hex_row(front: *mut u8, width: u32, height: u32, pitch: usize, bytes_per_pixel: usize, x: u32, y: u32, label: &[u8], value: u64) {
    draw_text(front, width, height, pitch, bytes_per_pixel, x, y, label, 0xA9B6B8);
    draw_text(front, width, height, pitch, bytes_per_pixel, x + 96, y, b"0X", 0xE2A642);
    for nibble in 0..16 {
        let shift = (15 - nibble) * 4;
        let digit = ((value >> shift) & 0xF) as u8;
        let glyph = if digit < 10 { b'0' + digit } else { b'A' + digit - 10 };
        draw_text(front, width, height, pitch, bytes_per_pixel, x + 108 + nibble as u32 * 6, y, &[glyph], 0xF5F3EA);
    }
}

fn render_vga(vector: u64, error: u64, rip: u64, fault_address: u64) {
    unsafe {
        let screen = 0xB8000 as *mut u16;
        for index in 0..(80 * 25) {
            ptr::write_volatile(screen.add(index), 0x4F20);
        }
        write_vga(screen, 2, b"NEBULAOS KERNEL FAULT");
        write_vga_hex(screen, 2 * 80 + 2, b"VECTOR", vector);
        write_vga_hex(screen, 3 * 80 + 2, b"ERROR", error);
        write_vga_hex(screen, 4 * 80 + 2, b"RIP", rip);
        if vector == 14 {
            write_vga_hex(screen, 5 * 80 + 2, b"CR2", fault_address);
        }
        write_vga(screen, 7 * 80 + 2, b"SYSTEM HALTED - CHECK SERIAL OUTPUT");
        let mut recent = [0u8; 64];
        let recent_len = super::log::snapshot(&mut recent);
        write_vga(screen, 9 * 80 + 2, &recent[..recent_len]);
    }
}

unsafe fn write_vga(screen: *mut u16, offset: usize, text: &[u8]) {
    for (index, byte) in text.iter().enumerate() {
        ptr::write_volatile(screen.add(offset + index), 0x4F00 | byte.to_ascii_uppercase() as u16);
    }
}

unsafe fn write_vga_hex(screen: *mut u16, row: usize, label: &[u8], value: u64) {
    write_vga(screen, row, label);
    for nibble in 0..16 {
        let digit = ((value >> ((15 - nibble) * 4)) & 0xF) as u8;
        let byte = if digit < 10 { b'0' + digit } else { b'A' + digit - 10 };
        ptr::write_volatile(screen.add(row + 8 + nibble), 0x4F00 | byte as u16);
    }
}

fn fill(front: *mut u8, width: u32, height: u32, pitch: usize, bytes_per_pixel: usize, color: u32) {
    fill_rect(front, width, height, pitch, bytes_per_pixel, 0, 0, width, height, color);
}

fn fill_rect(front: *mut u8, width: u32, height: u32, pitch: usize, bytes_per_pixel: usize, x: u32, y: u32, rect_width: u32, rect_height: u32, color: u32) {
    let right = x.saturating_add(rect_width).min(width);
    let bottom = y.saturating_add(rect_height).min(height);
    for pixel_y in y.min(bottom)..bottom {
        for pixel_x in x.min(right)..right {
            write_pixel(front, pitch, bytes_per_pixel, pixel_x, pixel_y, color);
        }
    }
}

fn draw_text(front: *mut u8, width: u32, height: u32, pitch: usize, bytes_per_pixel: usize, mut x: u32, y: u32, bytes: &[u8], color: u32) {
    for &byte in bytes {
        let rows = glyph(byte);
        for (row, bits) in rows.iter().enumerate() {
            for column in 0..5 {
                if bits & (1 << (4 - column)) != 0 {
                    fill_rect(front, width, height, pitch, bytes_per_pixel, x + column, y + row as u32, 1, 1, color);
                }
            }
        }
        x += 6;
    }
}

fn write_pixel(front: *mut u8, pitch: usize, bytes_per_pixel: usize, x: u32, y: u32, rgb: u32) {
    let channel = |value: u8, shift: u8, size: u8| -> u32 {
        let max = (1u32 << size) - 1;
        ((value as u32 * max + 127) / 255) << shift
    };
    let red = channel((rgb >> 16) as u8, RED_SHIFT.load(Ordering::Relaxed), RED_WIDTH.load(Ordering::Relaxed));
    let green = channel((rgb >> 8) as u8, GREEN_SHIFT.load(Ordering::Relaxed), GREEN_WIDTH.load(Ordering::Relaxed));
    let blue = channel(rgb as u8, BLUE_SHIFT.load(Ordering::Relaxed), BLUE_WIDTH.load(Ordering::Relaxed));
    let packed = red | green | blue;
    let offset = y as usize * pitch + x as usize * bytes_per_pixel;
    for byte in 0..bytes_per_pixel {
        unsafe { ptr::write_volatile(front.add(offset + byte), (packed >> (byte * 8)) as u8); }
    }
}

fn glyph(byte: u8) -> [u8; 7] {
    match byte.to_ascii_uppercase() {
        b'A' => [14,17,17,31,17,17,17], b'B' => [30,17,17,30,17,17,30],
        b'C' => [14,17,16,16,16,17,14], b'D' => [30,17,17,17,17,17,30],
        b'E' => [31,16,16,30,16,16,31], b'F' => [31,16,16,30,16,16,16],
        b'G' => [14,17,16,23,17,17,15], b'H' => [17,17,17,31,17,17,17],
        b'I' => [31,4,4,4,4,4,31], b'K' => [17,18,20,24,20,18,17],
        b'L' => [16,16,16,16,16,16,31], b'M' => [17,27,21,21,17,17,17],
        b'N' => [17,25,21,19,17,17,17], b'O' => [14,17,17,17,17,17,14],
        b'P' => [30,17,17,30,16,16,16], b'R' => [30,17,17,30,20,18,17],
        b'S' => [15,16,16,14,1,1,30], b'T' => [31,4,4,4,4,4,4],
        b'U' => [17,17,17,17,17,17,14], b'V' => [17,17,17,17,17,10,4],
        b'X' => [17,17,10,4,10,17,17], b'Y' => [17,17,10,4,4,4,4],
        b'0' => [14,17,19,21,25,17,14], b'1' => [4,12,4,4,4,4,14],
        b'2' => [14,17,1,2,4,8,31], b'3' => [30,1,1,14,1,1,30],
        b'4' => [2,6,10,18,31,2,2], b'5' => [31,16,16,30,1,1,30],
        b'6' => [14,16,16,30,17,17,14], b'7' => [31,1,2,4,8,8,8],
        b'8' => [14,17,17,14,17,17,14], b'9' => [14,17,17,15,1,1,14],
        b' ' => [0; 7], b'-' => [0,0,0,31,0,0,0], _ => [0; 7],
    }
}