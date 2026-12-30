use crate::print;
use lazy_static::lazy_static;
use spin::Mutex;
use x86_64::instructions::interrupts;
use x86_64::instructions::port::{Port, PortRead, PortWrite};
use x86_64::structures::idt::{InterruptDescriptorTable, InterruptStackFrame};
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

lazy_static! {
    pub static ref IRQ_HANDLERS: Mutex<[fn(); 16]> = Mutex::new([default_handler; 16]);

    static ref IDT: InterruptDescriptorTable = {
        let mut idt = InterruptDescriptorTable::new();
        idt.breakpoint.set_handler_fn(breakpoint_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        unsafe {
            idt.double_fault.set_handler_fn(double_fault_handler as extern "x86-interrupt" fn(InterruptStackFrame, u64) -> !).set_stack_index(crate::gdt::DOUBLE_FAULT_IST_INDEX);
        }
        idt[interrupt_index(0) as usize].set_handler_fn(irq0_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        idt[interrupt_index(1) as usize].set_handler_fn(irq1_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        idt[interrupt_index(2) as usize].set_handler_fn(irq2_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        idt[interrupt_index(3) as usize].set_handler_fn(irq3_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        idt[interrupt_index(4) as usize].set_handler_fn(irq4_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        idt[interrupt_index(5) as usize].set_handler_fn(irq5_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        idt[interrupt_index(6) as usize].set_handler_fn(irq6_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        idt[interrupt_index(7) as usize].set_handler_fn(irq7_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        idt[interrupt_index(8) as usize].set_handler_fn(irq8_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        idt[interrupt_index(9) as usize].set_handler_fn(irq9_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        idt[interrupt_index(10) as usize].set_handler_fn(irq10_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        idt[interrupt_index(11) as usize].set_handler_fn(irq11_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        idt[interrupt_index(12) as usize].set_handler_fn(irq12_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        idt[interrupt_index(13) as usize].set_handler_fn(irq13_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        idt[interrupt_index(14) as usize].set_handler_fn(irq14_handler as extern "x86-interrupt" fn(InterruptStackFrame));
        idt[interrupt_index(15) as usize].set_handler_fn(irq15_handler as extern "x86-interrupt" fn(InterruptStackFrame));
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
    print!("EXCEPTION: BREAKPOINT\n");
}

extern "x86-interrupt" fn double_fault_handler(_stack_frame: InterruptStackFrame, _error_code: u64) -> ! {
    panic!("EXCEPTION: DOUBLE FAULT");
}
