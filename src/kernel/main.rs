#![no_std]
#![no_main]

extern crate alloc;

use core::arch::asm;
use core::panic::PanicInfo;
use alloc::boxed::Box;

#[path = "../drivers/mod.rs"]
mod drivers;
#[path = "../userspace/mod.rs"]
mod userspace;
#[path = "mod.rs"]
mod kernel;

use kernel::boot_info::MemoryRegion;
use kernel::framebuffer::FramebufferWriter;
use kernel::memory::frame_allocator::FrameAllocator;
use kernel::memory::heap::KernelHeapAllocator;
use kernel::memory::virtual_memory::{VirtualMemory, KERNEL_HEAP_SIZE, KERNEL_HEAP_START};
use userspace::apps::settings::SettingsApp;
use userspace::apps::terminal::TerminalApp;
use userspace::desktop::window_manager::WindowManager;
use drivers::keyboard::Keyboard;
use drivers::mouse::Mouse;

const MULTIBOOT2_BOOTLOADER_MAGIC: u32 = 0x36D76289;
const COM1: u16 = 0x3F8;

#[global_allocator]
static KERNEL_ALLOCATOR: KernelHeapAllocator = KernelHeapAllocator::new();

extern "C" {
    static __kernel_start: u8;
    static __kernel_end: u8;
}

#[no_mangle]
pub extern "C" fn kernel_main(boot_magic: u32, boot_info: *const u8) -> ! {
    kernel::serial::initialize();
    unsafe { kernel::exceptions::initialize(); }
    unsafe { kernel::interrupts::initialize(); }
    serial_write(b"NebulaOS kernel online\r\n");
    serial_write(b"IDT exception handlers installed\r\n");

    if boot_magic != MULTIBOOT2_BOOTLOADER_MAGIC {
        serial_write(b"Boot protocol error: unexpected loader signature\r\n");
        halt();
    }

    serial_write(b"Boot protocol: Multiboot2\r\n");
    let boot_info = match unsafe { kernel::BootInfo::parse(boot_info) } {
        Ok(info) => info,
        Err(_) => {
            serial_write(b"Boot info parse failed\r\n");
            halt();
        }
    };

    serial_write(b"Boot info parsed; memory map available\r\n");

    let kernel_start = core::ptr::addr_of!(__kernel_start) as u64;
    let kernel_end = core::ptr::addr_of!(__kernel_end) as u64;
    let kernel_region = MemoryRegion {
        base: kernel_start,
        length: kernel_end.saturating_sub(kernel_start),
        kind: 0,
    };
    let framebuffer = boot_info.framebuffer();
    let mut frames = FrameAllocator::new(
        boot_info.memory_map(),
        kernel_region,
        boot_info.reserved_region(),
        framebuffer,
    );
    if frames.allocate_frame().is_some() {
        serial_write(b"Physical frame allocator: ready\r\n");
    } else {
        serial_write(b"Physical frame allocator: no frame available\r\n");
    }

    let mut virtual_memory = unsafe { VirtualMemory::from_boot_tables() };
    if virtual_memory.map_kernel_heap(&mut frames) {
        unsafe {
            KERNEL_ALLOCATOR.initialize(KERNEL_HEAP_START as usize, KERNEL_HEAP_SIZE);
        }
        let heap_probe = Box::new(0x4E45_4255u64);
        let heap_value = *heap_probe;
        if heap_value == 0x4E45_4255 {
            serial_write(b"Higher-half virtual memory and kernel heap: ready\r\n");
        } else {
            serial_write(b"Kernel heap allocation check failed\r\n");
            halt();
        }
        drop(heap_probe);
        let reclaimed_probe = Box::new(0x5245_5553u64);
        if *reclaimed_probe != 0x5245_5553 {
            serial_write(b"Kernel heap reclamation check failed\r\n");
            halt();
        }
        drop(reclaimed_probe);

        const RECLAIM_TEST_VIRTUAL: u64 = KERNEL_HEAP_START + KERNEL_HEAP_SIZE as u64;
        if let Some(frame) = frames.allocate_frame() {
            if virtual_memory.map_frame(RECLAIM_TEST_VIRTUAL, frame, &mut frames).is_some() {
                unsafe { (RECLAIM_TEST_VIRTUAL as *mut u64).write_volatile(0x4D41_5050); }
                let unmapped = virtual_memory.unmap_page(RECLAIM_TEST_VIRTUAL, &mut frames).ok();
                let reused = frames.allocate_frame();
                if unmapped == Some(frame) && reused == Some(frame) {
                    let _ = frames.deallocate_frame(frame);
                    serial_write(b"Page unmap and frame reclamation: ready\r\n");
                } else {
                    serial_write(b"Page unmap reclamation check failed\r\n");
                    halt();
                }
            } else {
                serial_write(b"Temporary page map failed\r\n");
                halt();
            }
        } else {
            serial_write(b"No frame for reclamation check\r\n");
            halt();
        }
    } else {
        serial_write(b"Kernel heap mapping failed\r\n");
        halt();
    }

    let mut display = framebuffer.and_then(|info| unsafe { FramebufferWriter::new(info) });
    if let Some(info) = framebuffer.filter(|_| display.is_some()) {
        kernel::fault_screen::register(info);
    }

    if framebuffer.is_some() && display.is_none() {
        serial_write(b"Framebuffer is outside the identity map\r\n");
    } else if display.is_none() {
        serial_write(b"No supported RGB framebuffer\r\n");
    }

    let screen_width = display.as_ref().map_or(800, FramebufferWriter::width);
    let screen_height = display.as_ref().map_or(600, FramebufferWriter::height);
    let mut settings = SettingsApp::new();
    let mut terminal = TerminalApp::new();
    let mut window_manager = WindowManager::new(screen_width, screen_height);
    if let Some(screen) = display.as_mut() {
        userspace::desktop::render_boot_screen(screen, 0);
        serial_write(b"Boot screen displayed\r\n");
    }

    let mut keyboard = match Keyboard::initialize() {
        Ok(keyboard) => {
            serial_write(b"PS/2 keyboard ready\r\n");
            Some(keyboard)
        }
        Err(_) => {
            serial_write(b"PS/2 keyboard unavailable\r\n");
            None
        }
    };
    let mut mouse = match Mouse::initialize() {
        Ok(mouse) => {
            serial_write(b"PS/2 mouse ready\r\n");
            Some(mouse)
        }
        Err(_) => {
            serial_write(b"PS/2 mouse unavailable\r\n");
            None
        }
    };

    if drivers::enable_interrupts(mouse.is_some()).is_ok() {
        kernel::interrupts::enable();
        serial_write(b"PIC, PIT and PS/2 IRQs enabled\r\n");
    } else {
        serial_write(b"PS/2 IRQ mode unavailable\r\n");
    }

    serial_write(b"System initialization complete; starting 10-second progress.\r\n");
    for step in 1..=10u8 {
        kernel::interrupts::wait_ticks(100);
        if let Some(screen) = display.as_mut() {
            userspace::desktop::render_boot_progress(screen, step * 10);
        }
    }
    kernel::interrupts::wait_ticks(15);

    if let Some(screen) = display.as_mut() {
        userspace::desktop::render(screen, &window_manager, &settings, &terminal);
        screen.present();
        serial_write(b"Desktop loaded\r\n");
    }

    serial_write(b"Polling input; typed keys are echoed to serial.\r\n");
    loop {
        if let Some(keyboard) = keyboard.as_mut() {
            if let Some(event) = keyboard.poll_event() {
                if event.pressed && !event.extended {
                    if let Some(byte) = event.ascii {
                        if !window_manager.handle_key(byte, &mut terminal) {
                            serial_write_byte(byte);
                        }
                    } else if event.scancode == 0x01 {
                        if window_manager.handle_escape() {
                            if let Some(screen) = display.as_mut() {
                                userspace::desktop::render(screen, &window_manager, &settings, &terminal);
                                screen.present();
                            }
                        }
                    }
                }
            }
        }
        if let Some(mouse) = mouse.as_mut() {
            if let Some(event) = mouse.poll_event() {
                let redraw = window_manager.handle_mouse(
                    event.delta_x,
                    event.delta_y,
                    event.buttons,
                    event.scroll_delta,
                    &mut settings,
                );
                if redraw {
                    if let Some(screen) = display.as_mut() {
                        userspace::desktop::render(screen, &window_manager, &settings, &terminal);
                        screen.present();
                    }
                }
            }
        }
        unsafe { asm!("hlt", options(nomem, nostack)); }
    }
}

fn serial_write(bytes: &[u8]) {
    kernel::log::record(bytes);
    for &byte in bytes {
        unsafe {
            while read_port(COM1 + 5) & 0x20 == 0 {
                asm!("pause", options(nomem, nostack, preserves_flags));
            }
            write_port(COM1, byte);
        }
    }
}

fn serial_write_byte(byte: u8) {
    kernel::log::record(&[byte]);
    unsafe {
        while read_port(COM1 + 5) & 0x20 == 0 {
            asm!("pause", options(nomem, nostack, preserves_flags));
        }
        write_port(COM1, byte);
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
    kernel::log::record_panic(_info);
    kernel::serial::write(b"\r\nKernel panic; see emergency screen and log buffer\r\n");
    kernel::fault_screen::render(u64::MAX, 0, 0, 0);
    halt()
}
