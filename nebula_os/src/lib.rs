#![no_std]
#![feature(abi_x86_interrupt)]
#![feature(alloc_error_handler)]

extern crate alloc;

pub mod serial;
pub mod vga;
pub mod interrupts;
pub mod exception;
pub mod gdt;
pub mod memory;
pub mod allocator;
pub mod window_manager;
pub mod apps;
pub mod nebula_fs;
pub mod process;
pub mod time;
pub mod ata;
pub mod keyboard;

use core::fmt::Write;
use x86_64::instructions::port::Port;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum QemuExitCode {
    Success = 0x10,
    Failed = 0x11,
}

pub fn exit_qemu(exit_code: QemuExitCode) -> ! {
    unsafe {
        let mut port: Port<u16> = Port::new(0xf4);
        port.write(exit_code as u16);
    }
    loop {}
}

pub fn hlt_loop() -> ! {
    loop {
        x86_64::instructions::hlt();
    }
}

pub fn reboot() -> ! {
    unsafe {
        let mut port: Port<u16> = Port::new(0x64);
        port.write(0xfeu16);
    }
    loop {}
}

#[no_mangle]
pub extern "C" fn kernel_main() -> ! {
    gdt::init();
    interrupts::init();
    x86_64::instructions::interrupts::enable();

    print!("NebulaOS booting...\n");

    loop {}
}

#[alloc_error_handler]
fn alloc_error_handler(layout: alloc::alloc::Layout) -> ! {
    panic!("allocation error: {:?}", layout)
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    serial_print!("{}\n", info);
    loop {}
}
