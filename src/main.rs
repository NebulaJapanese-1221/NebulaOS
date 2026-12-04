#![no_std]
#![no_main]

use core::arch::asm;
use core::panic::PanicInfo;

const MULTIBOOT2_BOOTLOADER_MAGIC: u32 = 0x36D76289;
const COM1: u16 = 0x3F8;

#[no_mangle]
pub extern "C" fn kernel_main(boot_magic: u32, _boot_info: u32) -> ! {
    serial_initialize();
    serial_write(b"NebulaOS kernel online\r\n");

    if boot_magic == MULTIBOOT2_BOOTLOADER_MAGIC {
        serial_write(b"Boot protocol: Multiboot2\r\n");
    } else {
        serial_write(b"Boot protocol error: unexpected loader signature\r\n");
    }

    serial_write(b"System halted; kernel bring-up is ready.\r\n");
    halt()
}

fn serial_initialize() {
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

fn serial_write(bytes: &[u8]) {
    for &byte in bytes {
        unsafe {
            while read_port(COM1 + 5) & 0x20 == 0 {
                asm!("pause", options(nomem, nostack, preserves_flags));
            }
            write_port(COM1, byte);
        }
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

fn halt() -> ! {
    loop {
        unsafe { asm!("cli; hlt", options(nomem, nostack)); }
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    serial_write(b"Kernel panic\r\n");
    halt()
}
