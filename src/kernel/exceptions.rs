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

use core::arch::asm;
use core::mem::size_of;
use core::ptr;

use super::serial;

const EXCEPTION_COUNT: usize = 32;
const IDT_ENTRIES: usize = 256;
const PRESENT_INTERRUPT_GATE: u8 = 0x8E;
const DOUBLE_FAULT_STACK_SIZE: usize = 16 * 1024;

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub(crate) struct IdtEntry {
    offset_low: u16,
    selector: u16,
    ist: u8,
    attributes: u8,
    offset_middle: u16,
    offset_high: u32,
    reserved: u32,
}

impl IdtEntry {
    const MISSING: Self = Self {
        offset_low: 0,
        selector: 0,
        ist: 0,
        attributes: 0,
        offset_middle: 0,
        offset_high: 0,
        reserved: 0,
    };

    fn interrupt(handler: u64, ist: u8) -> Self {
        Self {
            offset_low: handler as u16,
            selector: 0x08,
            ist: ist & 0x07,
            attributes: PRESENT_INTERRUPT_GATE,
            offset_middle: (handler >> 16) as u16,
            offset_high: (handler >> 32) as u32,
            reserved: 0,
        }
    }

    fn user_interrupt(handler: u64) -> Self {
        let mut entry = Self::interrupt(handler, 0);
        entry.attributes = 0xEE;
        entry
    }
}

pub(crate) fn make_interrupt_gate(handler: u64) -> IdtEntry {
    IdtEntry::interrupt(handler, 0)
}

pub(crate) unsafe fn idt_entries() -> *mut IdtEntry {
    ptr::addr_of_mut!(IDT).cast::<IdtEntry>()
}

pub(crate) unsafe fn load_idt() {
    let base = ptr::addr_of_mut!(IDT).cast::<IdtEntry>();
    let pointer = IdtPointer {
        limit: (size_of::<IdtEntry>() * IDT_ENTRIES - 1) as u16,
        base: base as u64,
    };
    asm!("lidt [{}]", in(reg) &pointer, options(readonly, nostack, preserves_flags));
}

#[repr(C, packed)]
struct IdtPointer {
    limit: u16,
    base: u64,
}

#[repr(C, packed)]
struct TaskStateSegment {
    reserved0: u32,
    rsp: [u64; 3],
    reserved1: u64,
    ist: [u64; 7],
    reserved2: u64,
    reserved3: u16,
    iomap_base: u16,
}

impl TaskStateSegment {
    const EMPTY: Self = Self {
        reserved0: 0,
        rsp: [0; 3],
        reserved1: 0,
        ist: [0; 7],
        reserved2: 0,
        reserved3: 0,
        iomap_base: 104,
    };
}

static mut IDT: [IdtEntry; IDT_ENTRIES] = [IdtEntry::MISSING; IDT_ENTRIES];
static mut TSS: TaskStateSegment = TaskStateSegment::EMPTY;
#[repr(align(16))]
struct ExceptionStack([u8; DOUBLE_FAULT_STACK_SIZE]);
static mut DOUBLE_FAULT_STACK: ExceptionStack = ExceptionStack([0; DOUBLE_FAULT_STACK_SIZE]);

extern "C" {
    static exception_stub_table: [u64; EXCEPTION_COUNT];
    static mut exception_tss_descriptor: [u64; 2];
    static syscall_entry: u8;
    static boot_stack_top: u8;
}

pub unsafe fn initialize() {
    let idt = ptr::addr_of_mut!(IDT).cast::<IdtEntry>();
    let stubs = ptr::addr_of!(exception_stub_table).cast::<u64>();
    initialize_tss();

    for vector in 0..EXCEPTION_COUNT {
        let handler = ptr::read_unaligned(stubs.add(vector));
        ptr::write(idt.add(vector), IdtEntry::interrupt(handler, if vector == 8 { 1 } else { 0 }));
    }
    ptr::write(idt.add(0x80), IdtEntry::user_interrupt(ptr::addr_of!(syscall_entry) as u64));

    let pointer = IdtPointer {
        limit: (size_of::<IdtEntry>() * IDT_ENTRIES - 1) as u16,
        base: idt as u64,
    };
    asm!("lidt [{}]", in(reg) &pointer, options(readonly, nostack, preserves_flags));
}

unsafe fn initialize_tss() {
    let tss = ptr::addr_of_mut!(TSS).cast::<u8>();
    let stack = ptr::addr_of_mut!(DOUBLE_FAULT_STACK.0).cast::<u8>();
    let stack_top = stack.add(DOUBLE_FAULT_STACK_SIZE) as u64;
    let kernel_stack_top = ptr::addr_of!(boot_stack_top) as u64;
    ptr::write_unaligned(tss.add(4).cast::<u64>(), kernel_stack_top);
    ptr::write_unaligned(tss.add(36).cast::<u64>(), stack_top);

    let tss_base = tss as u64;
    let tss_limit = (size_of::<TaskStateSegment>() - 1) as u64;
    let low = (tss_limit & 0xFFFF)
        | ((tss_base & 0x00FF_FFFF) << 16)
        | (0x89 << 40)
        | (((tss_limit >> 16) & 0x0F) << 48)
        | (((tss_base >> 24) & 0xFF) << 56);
    let descriptor = ptr::addr_of_mut!(exception_tss_descriptor).cast::<u64>();
    ptr::write_volatile(descriptor, low);
    ptr::write_volatile(descriptor.add(1), tss_base >> 32);

    asm!("ltr {selector:x}", selector = in(reg) 0x18u16, options(nostack, preserves_flags));
}

#[no_mangle]
pub extern "C" fn kernel_exception_dispatch(
    vector: u64,
    error: u64,
    rip: u64,
    fault_address: u64,
    registers: *const u64,
) -> ! {
    super::log::record_exception(vector, error, rip, fault_address);
    super::fault_screen::render(vector, error, rip, fault_address, registers);
    serial::write(b"\r\nCPU EXCEPTION vector=");
    serial::write_hex(vector);
    serial::write(b" error=");
    serial::write_hex(error);
    serial::write(b" rip=");
    serial::write_hex(rip);
    if vector == 14 {
        serial::write(b" cr2=");
        serial::write_hex(fault_address);
    }
    const REGISTER_NAMES: [&[u8]; 15] = [
        b"rax=", b"rbx=", b"rcx=", b"rdx=", b"rsi=", b"rdi=", b"rbp=", b"r8=", b"r9=", b"r10=", b"r11=", b"r12=", b"r13=", b"r14=", b"r15=",
    ];
    const REGISTER_OFFSETS: [usize; 15] = [14, 13, 12, 11, 9, 8, 10, 7, 6, 5, 4, 3, 2, 1, 0];
    for (name, offset) in REGISTER_NAMES.iter().zip(REGISTER_OFFSETS) {
        serial::write(b" ");
        serial::write(name);
        serial::write_hex(unsafe { registers.add(offset).read() });
    }
    serial::write(b"\r\nSystem halted\r\n");
    loop {
        unsafe { asm!("cli; hlt", options(nomem, nostack)); }
    }
}