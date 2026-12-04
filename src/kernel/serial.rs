use core::arch::asm;

const COM1: u16 = 0x3F8;

pub fn initialize() {
    unsafe {
        write_port(COM1 + 1, 0x00);
        write_port(COM1 + 3, 0x80);
        write_port(COM1, 0x03);
        write_port(COM1 + 1, 0x00);
        write_port(COM1 + 3, 0x03);
        write_port(COM1 + 2, 0xC7);
        write_port(COM1 + 4, 0x0B);
    }
}

pub fn write(bytes: &[u8]) {
    super::log::record(bytes);
    for &byte in bytes {
        write_byte(byte);
    }
}

pub fn write_byte(byte: u8) {
    unsafe {
        while read_port(COM1 + 5) & 0x20 == 0 {
            asm!("pause", options(nomem, nostack, preserves_flags));
        }
        write_port(COM1, byte);
    }
}

pub fn write_hex(value: u64) {
    write(b"0x");
    for shift in (0..16).rev() {
        let digit = ((value >> (shift * 4)) & 0xF) as u8;
        write_byte(if digit < 10 { b'0' + digit } else { b'A' + digit - 10 });
    }
}

unsafe fn write_port(port: u16, value: u8) {
    asm!("out dx, al", in("dx") port, in("al") value, options(nomem, nostack, preserves_flags));
}

unsafe fn read_port(port: u16) -> u8 {
    let value: u8;
    asm!("in al, dx", in("dx") port, out("al") value, options(nomem, nostack, preserves_flags));
    value
}