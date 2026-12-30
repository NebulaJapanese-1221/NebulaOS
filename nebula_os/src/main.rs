#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(nebula_os::test_runner)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use core::panic::PanicInfo;
use bootloader::{entry_point, BootInfo};

use nebula_os::{hlt_loop, print, println, window_manager};

entry_point!(kernel_main);

fn kernel_main(boot_info: &'static BootInfo) -> ! {
    nebula_os::init(boot_info);
    nebula_os::window_manager::gui();

    // Uncomment the following lines to have terminal mode instead of GUI mode
    // println!("Hello from Nebula OS!");
    // nebula_os::hlt_loop();
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    print!("{}\n", info);
    loop{}
}
