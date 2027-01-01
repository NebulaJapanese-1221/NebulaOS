#![no_std]
#![feature(abi_x86_interrupt)]
#![feature(alloc_error_handler)]

extern crate alloc;

pub mod allocator;
pub mod apps;
pub mod ata;
pub mod exception;
pub mod gdt;
pub mod graphics;
pub mod hardware;
pub mod interrupts;
pub mod keyboard;
pub mod memory;
pub mod mouse;
pub mod nebula_fs;
pub mod network;
pub mod partition;
pub mod process;
pub mod scheduler;
pub mod serial;
pub mod time;
pub mod vga;
pub mod window_manager;
pub mod xhci;
use core::fmt::Write;
use x86_64::instructions::port::Port;

#[inline(always)]
pub fn hlt() {
    unsafe {
        core::arch::asm!("hlt");
    }
}

#[inline(always)]
pub fn cli() {
    unsafe {
        core::arch::asm!("cli");
    }
}

#[inline(always)]
pub fn sti() {
    unsafe {
        core::arch::asm!("sti");
    }
}

#[inline(always)]
pub fn rdtsc() -> u64 {
    let lo: u32;
    let hi: u32;
    unsafe {
        core::arch::asm!("rdtsc", out("eax") lo, out("edx") hi,
                         options(nostack));
    }
    (hi as u64) << 32 | (lo as u64)
}

#[no_mangle]
pub extern "C" fn kernel_main(boot_info_ptr: u64) -> ! {
    gdt::init();
    interrupts::init();
    allocator::init_heap();
    memory::init(boot_info_ptr)
        .unwrap_or_else(|error| panic!("Physical memory initialization failed: {}", error));

    let mut framebuffer = graphics::Framebuffer::from_multiboot(boot_info_ptr)
        .unwrap_or_else(|error| panic!("Framebuffer initialization failed: {}", error));
    framebuffer.draw_boot_screen("Starting NebulaOS", 10);

    framebuffer.draw_boot_screen("Discovering hardware", 28);
    hardware::init(boot_info_ptr)
        .unwrap_or_else(|error| panic!("Hardware discovery failed: {}", error));
    xhci::init();
    network::init();
    ata::init();
    nebula_fs::zfs::init();
    framebuffer.draw_boot_screen("Initializing keyboard and mouse", 55);

    keyboard::init();
    if let Err(error) = mouse::init(framebuffer.width(), framebuffer.height()) {
        serial_print!("PS/2 mouse initialization failed: {}\n", error);
    }

    framebuffer.draw_boot_screen("Starting scheduler", 78);
    scheduler::init().unwrap_or_else(|error| panic!("Scheduler initialization failed: {}", error));

    framebuffer.draw_boot_screen("Starting the desktop", 100);
    serial_print!(
        "NebulaOS graphical desktop: {}x{}x{} framebuffer\n",
        framebuffer.width(),
        framebuffer.height(),
        framebuffer.bits_per_pixel()
    );
    x86_64::instructions::interrupts::enable();

    for _ in 0..30 {
        hlt();
    }

    window_manager::wm::gui(&mut framebuffer)
}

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

#[alloc_error_handler]
fn alloc_error_handler(layout: alloc::alloc::Layout) -> ! {
    panic!("allocation error: {:?}", layout)
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    serial_print!("{}\n", info);
    loop {}
}
