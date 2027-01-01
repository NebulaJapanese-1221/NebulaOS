use crate::print;
use core::fmt::Write;
use x86_64::registers::control::Cr2;
use x86_64::structures::idt::{InterruptStackFrame, PageFaultErrorCode};

/// Exception names for lookup
const EXCEPTION_NAMES: [&str; 32] = [
    "Divide By Zero",              // 0
    "Debug",                       // 1
    "Non-Maskable Interrupt",      // 2
    "Breakpoint",                  // 3
    "Overflow",                    // 4
    "Bound Range Exceeded",        // 5
    "Invalid Opcode",              // 6
    "Device Not Available",        // 7
    "Double Fault",                // 8
    "Coprocessor Segment Overrun", // 9
    "Invalid TSS",                 // 10
    "Segment Not Present",         // 11
    "Stack Segment Fault",         // 12
    "General Protection Fault",    // 13
    "Page Fault",                  // 14
    "Reserved",                    // 15 (Intel reserved)
    "x87 Floating-Point",          // 16
    "Alignment Check",             // 17
    "Machine Check",               // 18
    "SIMD Floating-Point",         // 19
    "Reserved",                    // 20
    "Reserved",                    // 21
    "Reserved",                    // 22
    "Reserved",                    // 23
    "Reserved",                    // 24
    "Reserved",                    // 25
    "Reserved",                    // 26
    "Reserved",                    // 27
    "Reserved",                    // 28
    "Reserved",                    // 29
    "Reserved",                    // 30
    "Reserved",                    // 31
];

/// Handle a CPU exception with full register dump
pub fn handle_exception(
    exception_num: u8,
    name: &str,
    error_code: Option<u64>,
    stack_frame: InterruptStackFrame,
) -> ! {
    // Disable interrupts to prevent re-entry
    x86_64::instructions::interrupts::disable();

    // Print exception header
    print!("\n");
    print!("========================================\n");
    print!(" CPU EXCEPTION\n");
    print!("========================================\n");
    print!(" Exception #{} : {}\n", exception_num, name);

    // Print error code if present
    if let Some(code) = error_code {
        print!(" Error Code : 0x{:08X}\n", code);
    }

    // For page faults, print additional info
    if exception_num == 14 {
        if let Some(code) = error_code {
            let pf_code = PageFaultErrorCode::from_bits_retain(code);
            print!(" Page Fault Info:\n");
            if pf_code.contains(PageFaultErrorCode::PROTECTION_VIOLATION) {
                print!("   - Cause: Page protection violation\n");
            } else {
                print!("   - Cause: Page not present\n");
            }
            if pf_code.contains(PageFaultErrorCode::CAUSED_BY_WRITE) {
                print!("   - Access: Write\n");
            } else {
                print!("   - Access: Read\n");
            }
            if pf_code.contains(PageFaultErrorCode::USER_MODE) {
                print!("   - Mode: User mode\n");
            } else {
                print!("   - Mode: Supervisor mode\n");
            }
            if pf_code.contains(PageFaultErrorCode::MALFORMED_TABLE) {
                print!("   - Detail: Reserved bit set\n");
            }
            if pf_code.contains(PageFaultErrorCode::INSTRUCTION_FETCH) {
                print!("   - Instruction Fetch: Yes\n");
            } else {
                print!("   - Instruction Fetch: No\n");
            }

            // Print CR2 (faulting linear address)
            let cr2 = Cr2::read();
            print!(" CR2 (Faulting Address): {:#018X}\n", cr2);
        }
    }

    // Print register state from stack frame
    print!("\n Register State:\n");
    print!("   RIP : {:#018X}\n", stack_frame.instruction_pointer);
    print!("   CS  : {:#06X}\n", stack_frame.code_segment);
    print!("   RFLAGS: {:#018X}\n", stack_frame.cpu_flags);
    print!("   RSP : {:#018X}\n", stack_frame.stack_pointer);
    print!("   SS  : {:#06X}\n", stack_frame.stack_segment);

    print!("\n========================================\n");
    print!(" SYSTEM HALTED\n");
    print!("========================================\n\n");

    // Halt forever
    loop {
        x86_64::instructions::hlt();
    }
}

/// Handle a triple fault - unrecoverable
pub fn handle_triple_fault() -> ! {
    x86_64::instructions::interrupts::disable();

    print!("\n");
    print!("========================================\n");
    print!(" TRIPLE FAULT\n");
    print!("========================================\n");
    print!(" The CPU encountered a triple fault and\n");
    print!(" cannot recover. System halted.\n");
    print!("========================================\n\n");

    loop {
        x86_64::instructions::hlt();
    }
}
