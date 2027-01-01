use crate::exception;
use lazy_static::lazy_static;
use spin::Mutex;
use x86_64::instructions::interrupts;
use x86_64::instructions::port::Port;
use x86_64::structures::idt::{InterruptDescriptorTable, InterruptStackFrame, PageFaultErrorCode};
use x86_64::PrivilegeLevel;

pub const PIC_1_OFFSET: u8 = 32;
pub const PIC_2_OFFSET: u8 = PIC_1_OFFSET + 8;

const PIC1_COMMAND: u16 = 0x20;
const PIC2_COMMAND: u16 = 0xA0;
const PIC1_DATA: u16 = 0x21;
const PIC2_DATA: u16 = 0xA1;

pub fn send_eoi(irq: u8) {
    if !crate::hardware::send_apic_eoi() {
        crate::hardware::InterruptController::end_of_interrupt(&crate::hardware::LegacyPic, irq);
    }
}

pub(crate) fn send_pic_eoi(irq: u8) {
    if irq >= 8 {
        unsafe { Port::new(PIC2_COMMAND).write(0x20u8) };
    }
    unsafe { Port::new(PIC1_COMMAND).write(0x20u8) };
}

lazy_static! {
    pub static ref INPUT_QUEUE: Mutex<InputQueue> = Mutex::new(InputQueue::new());
}

pub struct InputQueue {
    bytes: [u8; 128],
    head: usize,
    len: usize,
}

impl InputQueue {
    pub const fn new() -> Self {
        Self {
            bytes: [0; 128],
            head: 0,
            len: 0,
        }
    }

    pub fn push_back(&mut self, byte: u8) -> Result<(), ()> {
        if self.len == self.bytes.len() {
            return Err(());
        }
        let tail = (self.head + self.len) % self.bytes.len();
        self.bytes[tail] = byte;
        self.len += 1;
        Ok(())
    }

    pub fn pop_front(&mut self) -> Option<u8> {
        if self.len == 0 {
            return None;
        }
        let byte = self.bytes[self.head];
        self.head = (self.head + 1) % self.bytes.len();
        self.len -= 1;
        Some(byte)
    }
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
            let handler = {
                let handlers = IRQ_HANDLERS.lock();
                handlers[$irq]
            };
            handler();
            send_eoi($irq);
        }
    };
}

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

pub extern "x86-interrupt" fn irq0_handler(_stack_frame: InterruptStackFrame) {
    let handler = {
        let handlers = IRQ_HANDLERS.lock();
        handlers[0]
    };
    send_eoi(0);
    handler();
}

pub extern "x86-interrupt" fn apic_spurious_handler(_stack_frame: InterruptStackFrame) {}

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
        pub extern "x86-interrupt" fn $handler(
            _stack_frame: InterruptStackFrame,
            error_code: PageFaultErrorCode,
        ) {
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
exception_no_error!(
    coprocessor_segment_overrun_handler,
    9,
    "Coprocessor Segment Overrun"
);
exception_no_error!(
    x87_floating_point_handler,
    16,
    "x87 Floating-Point Exception"
);
exception_no_error!(
    simd_floating_point_handler,
    19,
    "SIMD Floating-Point Exception"
);

// Machine check is a diverging handler (returns !)
pub extern "x86-interrupt" fn machine_check_handler(_stack_frame: InterruptStackFrame) -> ! {
    exception::handle_exception(18, "Machine Check", None, _stack_frame);
}

// Exceptions with error codes (u64)
exception_with_error_u64!(invalid_tss_handler, 10, "Invalid TSS");
exception_with_error_u64!(segment_not_present_handler, 11, "Segment Not Present");
exception_with_error_u64!(stack_segment_fault_handler, 12, "Stack Segment Fault");
exception_with_error_u64!(
    general_protection_fault_handler,
    13,
    "General Protection Fault"
);
exception_with_error_u64!(alignment_check_handler, 17, "Alignment Check");

// Double fault is a diverging handler (returns !)
pub extern "x86-interrupt" fn double_fault_handler(
    _stack_frame: InterruptStackFrame,
    _error_code: u64,
) -> ! {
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
        unsafe {
            idt[0x80]
                .set_handler_addr(crate::scheduler::syscall_entry_address())
                .set_privilege_level(PrivilegeLevel::Ring3);
        }
        idt[0xFF].set_handler_fn(apic_spurious_handler);

        idt
    };
}

pub fn init() {
    remap_pic();
    IDT.load();
}

pub(crate) fn disable_pic() {
    unsafe {
        Port::<u8>::new(PIC1_DATA).write(u8::MAX);
        Port::<u8>::new(PIC2_DATA).write(u8::MAX);
    }
}

fn remap_pic() {
    let mut pic1_command: Port<u8> = Port::new(0x20);
    let mut pic1_data: Port<u8> = Port::new(0x21);
    let mut pic2_command: Port<u8> = Port::new(0xA0);
    let mut pic2_data: Port<u8> = Port::new(0xA1);
    let mut wait_port: Port<u8> = Port::new(0x80);

    unsafe {
        let pic1_mask = pic1_data.read();
        let pic2_mask = pic2_data.read();

        pic1_command.write(0x11);
        wait_port.write(0);
        pic2_command.write(0x11);
        wait_port.write(0);
        pic1_data.write(PIC_1_OFFSET);
        wait_port.write(0);
        pic2_data.write(PIC_2_OFFSET);
        wait_port.write(0);
        pic1_data.write(4);
        wait_port.write(0);
        pic2_data.write(2);
        wait_port.write(0);
        pic1_data.write(0x01);
        wait_port.write(0);
        pic2_data.write(0x01);
        wait_port.write(0);

        pic1_data.write(pic1_mask);
        pic2_data.write(pic2_mask);
    }
}

pub fn set_irq_handler(irq: u8, handler: fn()) {
    interrupts::without_interrupts(|| {
        let mut handlers = IRQ_HANDLERS.lock();
        handlers[irq as usize] = handler;

        if crate::hardware::apic_enabled() {
            if !crate::hardware::set_apic_irq_mask(irq, false) {
                crate::serial_print!("no IO APIC route is configured for IRQ {}\n", irq);
            }
            return;
        }
        if irq >= 8 {
            clear_irq_mask(2);
        }
        clear_irq_mask(irq);
    });
}

pub fn set_irq_mask(irq: u8) {
    if crate::hardware::apic_enabled() {
        if !crate::hardware::set_apic_irq_mask(irq, true) {
            crate::serial_print!("no IO APIC route is configured for IRQ {}\n", irq);
        }
        return;
    }
    let mut port: Port<u8> = Port::new(if irq < 8 { PIC1_DATA } else { PIC2_DATA });
    unsafe {
        let value = port.read() | (1 << (if irq < 8 { irq } else { irq - 8 }));
        port.write(value);
    }
}

pub fn clear_irq_mask(irq: u8) {
    if crate::hardware::apic_enabled() {
        if !crate::hardware::set_apic_irq_mask(irq, false) {
            crate::serial_print!("no IO APIC route is configured for IRQ {}\n", irq);
        }
        return;
    }
    let mut port: Port<u8> = Port::new(if irq < 8 { PIC1_DATA } else { PIC2_DATA });
    unsafe {
        let value = port.read() & !(1 << if irq < 8 { irq } else { irq - 8 });
        port.write(value);
    }
}

#[cfg(test)]
mod tests {
    use super::InputQueue;

    #[test]
    fn input_queue_preserves_order_across_wraparound() {
        let mut queue = InputQueue::new();
        for byte in 0..128 {
            queue.push_back(byte).unwrap();
        }
        for byte in 0..64 {
            assert_eq!(queue.pop_front(), Some(byte));
        }
        for byte in 128..192 {
            queue.push_back(byte).unwrap();
        }
        for byte in 64..192 {
            assert_eq!(queue.pop_front(), Some(byte));
        }
        assert_eq!(queue.pop_front(), None);
    }

    #[test]
    fn input_queue_reports_full_without_overwriting_pending_input() {
        let mut queue = InputQueue::new();
        for byte in 0..128 {
            queue.push_back(byte).unwrap();
        }
        assert!(queue.push_back(0xFF).is_err());
        assert_eq!(queue.pop_front(), Some(0));
    }
}

extern "x86-interrupt" fn breakpoint_handler(_stack_frame: InterruptStackFrame) {
    exception::handle_exception(3, "Breakpoint", None, _stack_frame);
    loop {}
}
