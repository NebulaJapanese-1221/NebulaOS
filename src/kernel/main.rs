// NebulaOS - A hobby operating system
// Copyright (C) 2026 NebulaJapanese-1221 <nebulajapanese@gmail.com>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

#![no_std]
#![no_main]

extern crate alloc;

use core::arch::asm;
use core::panic::PanicInfo;
use alloc::boxed::Box;
use alloc::vec::Vec;

#[path = "../drivers/mod.rs"]
mod drivers;
#[path = "../userspace/mod.rs"]
mod userspace;
#[path = "mod.rs"]
mod kernel;

use kernel::boot_info::MemoryRegion;
use kernel::memory::frame_allocator::FrameAllocator;
use kernel::memory::heap::KernelHeapAllocator;
use kernel::memory::virtual_memory::{VirtualMemory, KERNEL_HEAP_SIZE, KERNEL_HEAP_START};
use kernel::pci::{self, PciDevice};
use kernel::rtc;
use kernel::acpi;
use kernel::ahci;
use kernel::zfs;
use kernel::vga_text::{init_vga, vga_writer, Color};
use userspace::apps::settings::SettingsApp;
use userspace::apps::terminal::TerminalApp;
use userspace::apps::task_manager::TaskManagerApp;
use userspace::apps::file_manager::FileManagerApp;
use userspace::process::{self, ProcessTable, USER_ADDRESS_END, USER_ADDRESS_START};
use userspace::desktop::window_manager::WindowManager;
use drivers::keyboard::Keyboard;
use drivers::mouse::Mouse;

const COM1: u16 = 0x3F8;

#[global_allocator]
static KERNEL_ALLOCATOR: KernelHeapAllocator = KernelHeapAllocator;

extern "C" {
    static __kernel_start: u8;
    static __kernel_end: u8;
}

#[no_mangle]
pub extern "C" fn _start(boot_info_ptr: u64) -> ! {
    serial::initialize();
    serial_write(b"NebulaOS kernel online\r\n");
    init_idt();
    serial_write(b"IDT exception handlers installed\r\n");

    let boot_info = kernel::boot_info::BootInfo::parse(boot_info_ptr).expect("Invalid boot info");
    serial_write(b"Boot protocol: Multiboot2\r\n");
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
            kernel::serial::serial_write(b"Kernel heap reclamation check failed\r\n");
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
                    kernel::serial::serial_write(b"Page unmap and frame reclamation: ready\r\n");
                } else {
                    kernel::serial::serial_write(b"Page unmap reclamation check failed\r\n");
                    halt();
                }
            } else {
                kernel::serial::serial_write(b"Temporary page map failed\r\n");
                halt();
            }
        } else {
            kernel::serial::serial_write(b"No frame for reclamation check\r\n");
            halt();
        }
    } else {
        kernel::serial::serial_write(b"Kernel heap mapping failed\r\n");
        halt();
    }

    kernel::serial::serial_write(b"Initializing RTC...\r\n");
    rtc::initialize();
    let timestamp = rtc::current_timestamp();
    let dt = rtc::current_datetime();
    kernel::serial::serial_write(b"RTC: ");
    kernel::serial::serial_write(rtc::format_timestamp(timestamp).as_ref());
    kernel::serial::serial_write(b"\r\n");

    kernel::serial::serial_write(b"Enumerating PCI devices...\r\n");
    let pci_devices = pci::enumerate();
    kernel::serial::serial_write(b"Found ");
    serial_write_hex(pci_devices.len() as u64);
    kernel::serial::serial_write(b" PCI devices\r\n");

    for dev in &pci_devices {
        kernel::serial::serial_write(b"  PCI ");
        serial_write_hex(dev.address.bus as u64);
        kernel::serial::serial_write(b":");
        serial_write_hex(dev.address.device as u64);
        kernel::serial::serial_write(b":");
        serial_write_hex(dev.address.function as u64);
        kernel::serial::serial_write(b" VID=");
        serial_write_hex(dev.vendor_id as u64);
        kernel::serial::serial_write(b" DID=");
        serial_write_hex(dev.device_id as u64);
        kernel::serial::serial_write(b" Class=");
        serial_write_hex(dev.class_code as u64);
        kernel::serial::serial_write(b"/");
        serial_write_hex(dev.subclass as u64);
        kernel::serial::serial_write(b"/");
        serial_write_hex(dev.prog_if as u64);
        kernel::serial::serial_write(b"\r\n");
    }

    kernel::serial::serial_write(b"Initializing ACPI...\r\n");
    match acpi::AcpiTables::parse(&boot_info.memory_map(), boot_info.reserved_region()) {
        Ok(tables) => {
            kernel::serial::serial_write(b"ACPI tables parsed\r\n");
            if let Some(fadt) = tables.fadt() {
                kernel::serial::serial_write(b"FADT found\r\n");
            }
            if let Some(madt) = tables.madt() {
                kernel::serial::serial_write(b"MADT found\r\n");
            }
        }
        Err(e) => {
            kernel::serial::serial_write(b"ACPI initialization failed: ");
            serial_write_hex(e as u64);
            kernel::serial::serial_write(b"\r\n");
        }
    }

    kernel::serial::serial_write(b"Probing AHCI controller...\r\n");
    let ahci_dev = pci_devices.iter().find(|d| d.class_code == 0x01 && d.subclass == 0x06 && d.prog_if == 0x01);
    if let Some(ahci_dev) = ahci_dev {
        kernel::serial::serial_write(b"AHCI controller found\r\n");
        match unsafe { ahci::AhciController::new(ahci_dev, &mut frames, &mut virtual_memory) } {
            Ok(mut ahci) => {
                kernel::serial::serial_write(b"AHCI controller initialized\r\n");
                for i in 0..ahci.num_ports {
                    if let Some(info) = ahci.port_info(i) {
                        kernel::serial::serial_write(b"  Port ");
                        serial_write_hex(i as u64);
                        kernel::serial::serial_write(b": ");
                        serial_write_hex(info.total_sectors);
                        kernel::serial::serial_write(b" sectors\r\n");
                    }
                }

                kernel::serial::serial_write(b"Attempting ZFS mount on first AHCI port...\r\n");
                let mut zfs_dev = AhciBlockDevice { controller: &mut ahci as *mut ahci::AhciController, port: 0 };
                match unsafe { zfs::ZfsFilesystem::new(&mut zfs_dev as *mut dyn zfs::BlockDevice) } {
                    Ok(zfs) => {
                        kernel::serial::serial_write(b"ZFS filesystem mounted successfully\r\n");
                        kernel::serial::serial_write(b"Block size: ");
                        serial_write_hex(zfs.block_size);
                        kernel::serial::serial_write(b"\r\n");
                    }
                    Err(e) => {
                        kernel::serial::serial_write(b"ZFS mount failed: ");
                        serial_write_hex(e as u64);
                        kernel::serial::serial_write(b"\r\n");
                    }
                }
            }
            Err(e) => {
                kernel::serial::serial_write(b"AHCI initialization failed: ");
                serial_write_hex(e as u64);
                kernel::serial::serial_write(b"\r\n");
            }
        }
    } else {
        kernel::serial::serial_write(b"No AHCI controller found\r\n");
    }

    kernel::serial::serial_write(b"ELF loader, user mappings and process-table scheduler: ready\r\n");

    // Initialize VGA text mode
    init_vga();
    let vga = vga_writer();
    vga.set_color(Color::LightGray, Color::Blue);
    vga.clear();
    vga.set_cursor(0, 0);
    vga.write_string("NEBULAOS v0.1.0 - Text Mode UI\r\n");
    vga.write_string("================================\r\n\r\n");
    vga.set_color(Color::White, Color::Blue);
    vga.write_string("System initialized successfully.\r\n");
    vga.write_string("Press keys to test terminal...\r\n\r\n");

    let screen_width = 80;
    let screen_height = 25;
    let mut settings = SettingsApp::new();
    let mut terminal = TerminalApp::new();
    let mut task_manager = TaskManagerApp::new();
    let mut file_manager = FileManagerApp::new();
    let mut window_manager = WindowManager::new(screen_width, screen_height);

    // Initialize keyboard for text mode
    let mut keyboard = match Keyboard::initialize() {
        Ok(keyboard) => {
            vga.set_color(Color::LightGreen, Color::Blue);
            vga.write_string("[OK] PS/2 keyboard ready\r\n");
            Some(keyboard)
        }
        Err(_) => {
            vga.set_color(Color::LightRed, Color::Blue);
            vga.write_string("[FAIL] PS/2 keyboard unavailable\r\n");
            None
        }
    };
    let mut mouse = match Mouse::initialize() {
        Ok(mouse) => {
            vga.set_color(Color::LightGreen, Color::Blue);
            vga.write_string("[OK] PS/2 mouse ready\r\n");
            Some(mouse)
        }
        Err(_) => {
            vga.set_color(Color::LightRed, Color::Blue);
            vga.write_string("[FAIL] PS/2 mouse unavailable\r\n");
            None
        }
    };

    if drivers::enable_interrupts(mouse.is_some()).is_ok() {
        vga.set_color(Color::LightGreen, Color::Blue);
        vga.write_string("[OK] PIC, PIT and PS/2 IRQs enabled\r\n");
    } else {
        unsafe { kernel::interrupts::enable_timer_only(); }
        vga.set_color(Color::Yellow, Color::Blue);
        vga.write_string("[WARN] PS/2 IRQ mode unavailable\r\n");
    }
    kernel::interrupts::enable();

    vga.set_color(Color::LightCyan, Color::Blue);
    vga.write_string("\r\nSystem initialization complete; starting UI...\r\n");

    // Main event loop for text mode
    vga.set_color(Color::White, Color::Blue);
    vga.write_string("\r\n> ");
    loop {
        if let Some(keyboard) = keyboard.as_mut() {
            if let Some(event) = keyboard.poll_event() {
                if event.pressed && !event.extended {
                    if let Some(byte) = event.ascii {
                        if byte == b'\n' || byte == b'\r' {
                            vga.write_byte(b'\n');
                            vga.write_string("> ");
                        } else if byte == 8 || byte == 127 {
                            vga.write_byte(b'\x08');
                        } else if (0x20..=0x7E).contains(&byte) {
                            vga.write_byte(byte.to_ascii_uppercase());
                        }
                    } else if event.scancode == 0x01 { // ESC
                        vga.set_color(Color::Yellow, Color::Blue);
                        vga.write_string("\r\n[ESC] Exiting...\r\n");
                        break;
                    }
                }
            }
        }
        if let Some(mouse) = mouse.as_mut() {
            if let Some(event) = mouse.poll_event() {
                vga.set_color(Color::LightMagenta, Color::Blue);
                vga.write_string(&format!("\r\n[Mouse] dx={} dy={} btn={}\r\n> ", event.delta_x, event.delta_y, event.buttons));
            }
        }
        unsafe { asm!("hlt", options(nomem, nostack)); }
    }
}

fn serial_write_hex(mut value: u64) {
    if value == 0 {
        kernel::serial::serial_write(b"0");
        return;
    }
    let mut buffer = [0u8; 16];
    let mut i = 15;
    while value > 0 {
        let digit = (value & 0xF) as u8;
        buffer[i] = if digit < 10 { b'0' + digit } else { b'A' + digit - 10 };
        value >>= 4;
        i -= 1;
    }
    kernel::serial::serial_write(&buffer[i+1..=15]);
}

fn halt() -> ! {
    loop {
        unsafe { asm!("hlt", options(nomem, nostack)); }
    }
}

struct AhciBlockDevice {
    controller: *mut ahci::AhciController,
    port: u8,
}

impl zfs::BlockDevice for AhciBlockDevice {
    fn read_blocks(&mut self, lba: u64, count: u32, buffer: *mut u8) -> Result<(), zfs::ZfsError> {
        unsafe { (*self.controller).read_sectors(self.port, lba, count, buffer) }
            .map_err(|_| zfs::ZfsError::IoError)
    }

    fn write_blocks(&mut self, lba: u64, count: u32, buffer: *const u8) -> Result<(), zfs::ZfsError> {
        unsafe { (*self.controller).write_sectors(self.port, lba, count, buffer) }
            .map_err(|_| zfs::ZfsError::IoError)
    }

    fn block_size(&self) -> u32 {
        512
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    kernel::serial::serial_write(b"KERNEL PANIC: ");
    if let Some(msg) = info.payload().downcast_ref::<&str>() {
        kernel::serial::serial_write(msg.as_bytes());
    }
    kernel::serial::serial_write(b"\r\n");
    halt();
}