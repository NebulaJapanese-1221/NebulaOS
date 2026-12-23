//! Interrupt Descriptor Table (IDT) and PIC Management

use x86_64::structures::idt::{InterruptDescriptorTable, InterruptStackFrame, PageFaultErrorCode};
use x86_64::instructions::port::Port;
use spin::Mutex;
use lazy_static::lazy_static;
use crate::gdt::DOUBLE_FAULT_IST_INDEX;
use crate::{serial_println, print, println};

lazy_static! {
    static ref IDT: InterruptDescriptorTable = {
        let mut idt = InterruptDescriptorTable::new();
        idt.breakpoint.set_handler_fn(breakpoint_handler);
        idt.page_fault.set_handler_fn(page_fault_handler);
        idt.double_fault.set_handler_fn(double_fault_handler);
        idt.general_protection_fault.set_handler_fn(general_protection_fault_handler);
        idt[InterruptIndex::Timer.as_u8()].set_handler_fn(timer_interrupt_handler);
        idt[InterruptIndex::Keyboard.as_u8()].set_handler_fn(keyboard_interrupt_handler);
        idt
    };
    
    pub static ref PICS: Mutex<ChainedPics> = Mutex::new(unsafe { ChainedPics::new(0x20, 0xA0) });
}

pub fn init_idt() {
    IDT.load();
}

pub const PIC_1_OFFSET: u8 = 0x20;
pub const PIC_2_OFFSET: u8 = PIC_1_OFFSET + 8;

pub struct ChainedPics {
    command_1: Port<u8>,
    data_1: Port<u8>,
    command_2: Port<u8>,
    data_2: Port<u8>,
}

impl ChainedPics {
    pub const unsafe fn new(offset_1: u8, offset_2: u8) -> ChainedPics {
        ChainedPics {
            command_1: Port::new(offset_1),
            data_1: Port::new(offset_1 + 1),
            command_2: Port::new(offset_2),
            data_2: Port::new(offset_2 + 1),
        }
    }
    
    pub fn initialize(&mut self) {
        let wait = || x86_64::instructions::nop();
        
        self.command_1.write(0x11);
        wait();
        self.command_2.write(0x11);
        wait();
        
        self.data_1.write(PIC_1_OFFSET);
        wait();
        self.data_2.write(PIC_2_OFFSET);
        wait();
        
        self.data_1.write(0x04);
        wait();
        self.data_2.write(0x02);
        wait();
        
        self.data_1.write(0x01);
        wait();
        self.data_2.write(0x01);
        wait();
        
        self.data_1.write(0x00);
        wait();
        self.data_2.write(0x00);
        wait();
    }
    
    pub fn notify_end_of_interrupt(&mut self, interrupt_id: u8) {
        if interrupt_id >= PIC_2_OFFSET {
            self.command_2.write(0x20);
        }
        self.command_1.write(0x20);
    }
}

#[derive(Debug, Clone, Copy)]
#[repr(u8)]
pub enum InterruptIndex {
    Timer = PIC_1_OFFSET,
    Keyboard = PIC_1_OFFSET + 1,
}

impl InterruptIndex {
    fn as_u8(self) -> u8 {
        self as u8
    }
}

extern "x86-interrupt" fn breakpoint_handler(stack_frame: InterruptStackFrame) {
    println!("EXCEPTION: BREAKPOINT\n{:#?}", stack_frame);
}

extern "x86-interrupt" fn double_fault_handler(stack_frame: InterruptStackFrame, _error_code: u64) -> ! {
    panic!("EXCEPTION: DOUBLE FAULT\n{:#?}", stack_frame);
}

extern "x86-interrupt" fn page_fault_handler(stack_frame: InterruptStackFrame, error_code: PageFaultErrorCode) {
    use x86_64::registers::control::Cr2;
    println!("EXCEPTION: PAGE FAULT");
    println!("Accessed Address: {:?}", Cr2::read());
    println!("Error Code: {:?}", error_code);
    println!("{:#?}", stack_frame);
}

extern "x86-interrupt" fn general_protection_fault_handler(stack_frame: InterruptStackFrame, error_code: u64) {
    println!("EXCEPTION: GENERAL PROTECTION FAULT");
    println!("Error Code: {}", error_code);
    println!("{:#?}", stack_frame);
}

extern "x86-interrupt" fn timer_interrupt_handler(_stack_frame: InterruptStackFrame) {
    unsafe { PICS.lock().notify_end_of_interrupt(InterruptIndex::Timer.as_u8()); }
}

extern "x86-interrupt" fn keyboard_interrupt_handler(_stack_frame: InterruptStackFrame) {
    use x86_64::instructions::port::Port;
    let mut port = Port::new(0x60);
    let scancode: u8 = unsafe { port.read() };
    crate::task::keyboard::add_scancode(scancode);
    unsafe { PICS.lock().notify_end_of_interrupt(InterruptIndex::Keyboard.as_u8()); }
}