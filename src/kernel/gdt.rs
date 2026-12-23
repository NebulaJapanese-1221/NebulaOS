//! Global Descriptor Table (GDT) Setup

use x86_64::instructions::tables::load_tss;
use x86_64::registers::segmentation::{CS, Segment};
use x86_64::structures::gdt::{Descriptor, GlobalDescriptorTable, SegmentSelector};
use x86_64::structures::tss::TaskStateSegment;
use x86_64::VirtAddr;

pub const DOUBLE_FAULT_IST_INDEX: u16 = 0;

static mut TSS: TaskStateSegment = TaskStateSegment::new();
static mut GDT: GlobalDescriptorTable = GlobalDescriptorTable::new();
static mut CODE_SELECTOR: SegmentSelector = SegmentSelector(0);
static mut TSS_SELECTOR: SegmentSelector = SegmentSelector(0);

pub fn init() {
    use x86_64::instructions::tables::lgdt;
    
    let tss = unsafe { &mut TSS };
    tss.interrupt_stack_table[DOUBLE_FAULT_IST_INDEX as usize] = {
        const STACK_SIZE: usize = 4096 * 5;
        static mut STACK: [u8; STACK_SIZE] = [0; STACK_SIZE];
        let stack_start = VirtAddr::from_ptr(unsafe { &STACK });
        stack_start + STACK_SIZE
    };
    
    let gdt = unsafe { &mut GDT };
    let code_selector = gdt.add_entry(Descriptor::kernel_code_segment());
    let tss_selector = gdt.add_entry(Descriptor::tss_segment(tss));
    
    unsafe { CODE_SELECTOR = code_selector; }
    unsafe { TSS_SELECTOR = tss_selector; }
    
    gdt.load();
    unsafe {
        CS::set_reg(code_selector);
        load_tss(tss_selector);
    }
}