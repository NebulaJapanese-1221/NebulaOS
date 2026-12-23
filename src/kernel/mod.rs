//! Kernel Module

pub mod gdt;
pub mod interrupts;
pub mod memory;
pub mod serial;
pub mod vga_buffer;
pub mod task;

use crate::vga_buffer::{Color, ColorCode, Writer};
use core::fmt::Write;

pub fn init() {
    // Additional kernel initialization can go here
}

pub fn hlt_loop() -> ! {
    loop {
        x86_64::instructions::hlt();
    }
}