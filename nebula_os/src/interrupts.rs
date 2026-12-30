use crate::print;
use crate::exception;
use lazy_static::lazy_static;
use spin::Mutex;
use x86_64::instructions::interrupts;
use x86_64::instructions::port::{Port, PortRead, PortWrite};
use x86_64::registers::control::Cr2;
use x86_64::structures::idt::{InterruptDescriptorTable, InterruptStackFrame, PageFaultErrorCode};
use alloc::collections::VecDeque;

pub const PIC_1_OFFSET: u8 = 32;
pub const PIC_2_OFFSET: u8 = PIC_1_OFFSET + 8;

const PIC1: u16 = 0x21;
const PIC2: u16 = 0xA1;

pub fn send_eoi(irq: u8) {
    if irq >= 8 {
        unsafe { Port::new(PIC2).write(0x20u8) };
    }
    unsafe { Port::new(PIC1).write(0x20u8) };
}

lazy_static! {
    // Global keyboard‐scancode queue
    pub static ref INPUT_QUEUE: Mutex<VecDeque<u8>> =
        Mutex::new(VecDeque::new());
}

// Translate IRQ into system interrupt
fn interrupt_index(irq: u8) -> u8 {
    PIC_1_OFFSET + irq
}

fn default_handler() {
    return;
}

macro_rules! irq_handler {
    ($handler:ident, $irq:expr) => {
        pub extern "x86-interrupt" fn $handler(_stack_frame: InterruptStackFrame) {
            let handlers = IRQ_HANDLERS.lock();
            handlers[$irq]();
            send_eoi(interrupt_index($irq));
        }
    };
}

irq_handler!(irq0_handler, 0);
irq_handler!(irq1_handler, 1);
irq_handler!(irq2_handler, 2);
irq_handler!(irq3_handler, 3);
irq_handler!(irq4_handler, 4);
irq_handler!(irq5_handler, 5);
irq_handler!(irq6_handler, 6);
irq_handler!(irq7_handler, 7);
irq_handler!(irq8_handler, 8);
irq_handler!(irq9_handler, 9);
irq_handler!(irq10_handler, 10);
irq_handler!(irq11_handler, 11);
irq_handler!(irq12_handler, 12);
irq_handler!(irq13_handler, 13);
irq_handler!(irq14_handler, 14);
irq_handler!(irq15_handler, 15);

// Exceptions without error codes
macro_rules! exception_no_error {
    ($handler:ident, $num:expr, $name:expr) => {
        pub extern "x86-interrupt" fn $handler(_stack_frame: InterruptStackFrame) {
            exception::handle_exception($num, $name, None, _stack_frame);
            loop {}
        }
    };
}

// Exceptions with error codes (u64)
macro_rules! exception_with_error_u64 {
    ($handler:ident, $num:expr, $name:expr) => {
        pub extern "x86-interrupt" fn $handler(_stack_frame: InterruptStackFrame, error_code: u64) {
            exception::handle_exception($num, $name, Some(error_code), _stack_frame);
            loop {}
        }
    };
}

// Exception with PageFaultErrorCode
macro_rules! exception_page_fault {
    ($handler:ident, $num:expr, $name:expr) => {
        pub extern "x86-interrupt" fn $handler(_stack_frame: InterruptStackFrame, error_code: PageFaultErrorCode) {
            exception::handle_exception($num, $name, Some(error_code.bits()), _stack_frame);
            loop {}
        }
    };
}

// Exceptions without error codes (0-31, excluding those with error codes)
exception_no_error!(divide_by_zero_handler, 0, "Divide By Zero");
exception_no_error!(debug_handler, 1, "Debug");
exception_no_error!(nmi_handler, 2, "Non-Maskable Interrupt");
exception_no_error!(overflow_handler, 4, "Overflow");
exception_no_error!(bound_range_exceeded_handler, 5, "Bound Range Exceeded");
exception_no_error!(invalid_opcode_handler, 6, "Invalid Opcode");
exception_no_error!(device_not_available_handler, 7, "Device Not Available");
exception_no_error!(coprocessor_segment_overrun_handler, 9, "Coprocessor Segment Overrun");
exception_no_error!(x87_floating_point_handler, 16, "x87 Floating-Point Exception");
exception_no_error!(simd_floating_point_handler, 19, "SIMD Floating-Point Exception");

// Machine check is a diverging handler (returns !)
pub extern "x86-interrupt" fn machine_check_handler(_stack_frame: InterruptStackFrame) -> ! {
    exception::handle_exception(18, "Machine Check", None, _stack_frame);
}

// Reserved exceptions (no error code)
exception_no_error!(reserved_15_handler, 15, "Reserved");
exception_no_error!(reserved_20_handler, 20, "Reserved");
exception_no_error!(reserved_21_handler, 21, "Reserved");
exception_no_error!(reserved_22_handler, 22, "Reserved");
exception_no_error!(reserved_23_handler, 23, "Reserved");
exception_no_error!(reserved_24_handler, 24, "Reserved");
exception_no_error!(reserved_25_handler, 25, "Reserved");
exception_no_error!(reserved_26_handler, 26, "Reserved");
exception_no_error!(reserved_27_handler, 27, "Reserved");
exception_no_error!(reserved_28_handler, 28, "Reserved");
exception_no_error!(reserved_29_handler, 29, "Reserved");
exception_no_error!(reserved_30_handler, 30, "Reserved");
exception_no_error!(reserved_31_handler, 31, "Reserved");

// Exceptions with error codes (u64)
exception_with_error_u64!(invalid_tss_handler, 10, "Invalid TSS");
exception_with_error_u64!(segment_not_present_handler, 11, "Segment Not Present");
exception_with_error_u64!(stack_segment_fault_handler, 12, "Stack Segment Fault");
exception_with_error_u64!(general_protection_fault_handler, 13, "General Protection Fault");
exception_with_error_u64!(alignment_check_handler, 17, "Alignment Check");

// Double fault is a diverging handler (returns !)
pub extern "x86-interrupt" fn double_fault_handler(_stack_frame: InterruptStackFrame, _error_code: u64) -> ! {
    exception::handle_exception(8, "Double Fault", Some(_error_code), _stack_frame);
}

// Page fault with PageFaultErrorCode type
exception_page_fault!(page_fault_handler, 14, "Page Fault");

lazy_static! {
    pub static ref IRQ_HANDLERS: Mutex<[fn(); 16]> = Mutex::new([default_handler; 16]);

    static ref IDT: InterruptDescriptorTable = {
        let mut idt = InterruptDescriptorTable::new();

        // Exceptions without error codes
        idt.divide_error.set_handler_fn(divide_by_zero_handler);
        idt.debug.set_handler_fn(debug_handler);
        idt.non_maskable_interrupt.set_handler_fn(nmi_handler);
        idt.breakpoint.set_handler_fn(breakpoint_handler);
        idt.overflow.set_handler_fn(overflow_handler);
        idt.bound_range_exceeded.set_handler_fn(bound_range_exceeded_handler);
        idt.invalid_opcode.set_handler_fn(invalid_opcode_handler);
        idt.device_not_available.set_handler_fn(device_not_available_handler);
        idt.x87_floating_point.set_handler_fn(x87_floating_point_handler);
        idt.machine_check.set_handler_fn(machine_check_handler);
        idt.simd_floating_point.set_handler_fn(simd_floating_point_handler);

        // Reserved exceptions
        idt[15].set_handler_fn(reserved_15_handler);
        idt[20].set_handler_fn(reserved_20_handler);
        idt[21].set_handler_fn(reserved_21_handler);
        idt[22].set_handler_fn(reserved_22_handler);
        idt[23].set_handler_fn(reserved_23_handler);
        idt[24].set_handler_fn(reserved_24_handler);
        idt[25].set_handler_fn(reserved_25_handler);
        idt[26].set_handler_fn(reserved_26_handler);
        idt[27].set_handler_fn(reserved_27_handler);
        idt[28].set_handler_fn(reserved_28_handler);
        idt[29].set_handler_fn(reserved_29_handler);
        idt[30].set_handler_fn(reserved_30_handler);
        idt[31].set_handler_fn(reserved_31_handler);

        // Exceptions with error codes (u64)
        unsafe {
            idt.double_fault.set_handler_fn(double_fault_handler).set_stack_index(crate::gdt::DOUBLE_FAULT_IST_INDEX);
        }
        idt.invalid_tss.set_handler_fn(invalid_tss_handler);
        idt.segment_not_present.set_handler_fn(segment_not_present_handler);
        idt.stack_segment_fault.set_handler_fn(stack_segment_fault_handler);
        idt.general_protection_fault.set_handler_fn(general_protection_fault_handler);
        idt.alignment_check.set_handler_fn(alignment_check_handler);

        // Page fault with PageFaultErrorCode type
        idt.page_fault.set_handler_fn(page_fault_handler);

        // IRQs
        idt[interrupt_index(0) as usize].set_handler_fn(irq0_handler);
        idt[interrupt_index(1) as usize].set_handler_fn(irq1_handler);
        idt[interrupt_index(2) as usize].set_handler_fn(irq2_handler);
        idt[interrupt_index(3) as usize].set_handler_fn(irq3_handler);
        idt[interrupt_index(4) as usize].set_handler_fn(irq4_handler);
        idt[interrupt_index(5) as usize].set_handler_fn(irq5_handler);
        idt[interrupt_index(6) as usize].set_handler_fn(irq6_handler);
        idt[interrupt_index(7) as usize].set_handler_fn(irq7_handler);
        idt[interrupt_index(8) as usize].set_handler_fn(irq8_handler);
        idt[interrupt_index(9) as usize].set_handler_fn(irq9_handler);
        idt[interrupt_index(10) as usize].set_handler_fn(irq10_handler);
        idt[interrupt_index(11) as usize].set_handler_fn(irq11_handler);
        idt[interrupt_index(12) as usize].set_handler_fn(irq12_handler);
        idt[interrupt_index(13) as usize].set_handler_fn(irq13_handler);
        idt[interrupt_index(14) as usize].set_handler_fn(irq14_handler);
        idt[interrupt_index(15) as usize].set_handler_fn(irq15_handler);

        idt
    };
}

pub fn init() {
    IDT.load();
}

pub fn set_irq_handler(irq: u8, handler: fn()) {
    interrupts::without_interrupts(|| {
        let mut handlers = IRQ_HANDLERS.lock();
        handlers[irq as usize] = handler;

        clear_irq_mask(irq);
    });
}

pub fn set_irq_mask(irq: u8) {
    let mut port: Port<u8> = Port::new(if irq < 8 { PIC1 } else { PIC2 });
    unsafe {
        let value = port.read() | (1 << (if irq < 8 { irq } else { irq - 8 }));
        port.write(value);
    }
}

pub fn clear_irq_mask(irq: u8) {
    let mut port: Port<u8> = Port::new(if irq < 8 { PIC1 } else { PIC2 });
    unsafe {
        let value = port.read() & !(1 << if irq < 8 { irq } else { irq - 8 });
        port.write(value);
    }
}

extern "x86-interrupt" fn breakpoint_handler(_stack_frame: InterruptStackFrame) {
    exception::handle_exception(3, "Breakpoint", None, _stack_frame);
    loop {}
}
