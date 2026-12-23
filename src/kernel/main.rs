//! NebulaOS Kernel Entry Point

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![feature(abi_x86_interrupt)]
#![feature(alloc_error_handler)]
#![feature(const_mut_refs)]
#![feature(naked_functions)]
#![feature(panic_info_message)]
#![feature(asm_const)]
#![feature(asm_sym)]
#![feature(concat_idents)]
#![feature(const_format_args)]
#![feature(format_args_nl)]

extern crate alloc;

use bootloader::{entry_point, BootInfo};
use core::panic::PanicInfo;

mod gdt;
mod interrupts;
mod memory;
mod serial;
mod vga_buffer;

entry_point!(kernel_main);

fn kernel_main(boot_info: &'static BootInfo) -> ! {
    init(boot_info);
    
    #[cfg(test)]
    test_main();
    
    println!("NebulaOS initialized successfully!");
    println!("Welcome to NebulaOS v0.1.0");
    
    loop {
        x86_64::instructions::hlt();
    }
}

fn init(boot_info: &'static BootInfo) {
    gdt::init();
    interrupts::init_idt();
    unsafe { interrupts::PICS.lock().initialize() };
    x86_64::instructions::interrupts::enable();
    
    memory::init(boot_info);
    
    serial::init();
    vga_buffer::init();
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    serial_println!("KERNEL PANIC: {}", info);
    println!("KERNEL PANIC: {}", info);
    loop {
        x86_64::instructions::hlt();
    }
}

#[alloc_error_handler]
fn alloc_error_handler(layout: alloc::alloc::Layout) -> ! {
    panic!("Allocation error: {:?}", layout);
}

#[cfg(test)]
fn test_main() {
    println!("Running tests...");
}