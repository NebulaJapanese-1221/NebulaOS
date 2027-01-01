use core::cell::UnsafeCell;
use lazy_static::lazy_static;
use x86_64::structures::gdt::{Descriptor, GlobalDescriptorTable, SegmentSelector};
use x86_64::structures::tss::TaskStateSegment;
use x86_64::{PrivilegeLevel, VirtAddr};

pub const DOUBLE_FAULT_IST_INDEX: u16 = 0;

struct TssCell(UnsafeCell<TaskStateSegment>);

// The TSS is updated only with interrupts disabled on the single supported CPU.
unsafe impl Sync for TssCell {}

static TSS: TssCell = TssCell(UnsafeCell::new(TaskStateSegment::new()));

const INTERRUPT_STACK_SIZE: usize = 4096 * 5;
#[repr(align(16))]
struct InterruptStack([u8; INTERRUPT_STACK_SIZE]);
static mut INTERRUPT_STACK: InterruptStack = InterruptStack([0; INTERRUPT_STACK_SIZE]);

lazy_static! {
    static ref GDT: (GlobalDescriptorTable, Selectors) = {
        let mut gdt = GlobalDescriptorTable::new();
        let code_selector = gdt.add_entry(Descriptor::kernel_code_segment());
        let data_selector = gdt.add_entry(Descriptor::kernel_data_segment());
        let user_code_selector = gdt.add_entry(Descriptor::user_code_segment());
        let user_data_selector = gdt.add_entry(Descriptor::user_data_segment());
        let tss = unsafe { &*TSS.0.get() };
        let tss_selector = gdt.add_entry(Descriptor::tss_segment(tss));
        (
            gdt,
            Selectors {
                code_selector,
                data_selector,
                user_code_selector: SegmentSelector::new(
                    user_code_selector.0 >> 3,
                    PrivilegeLevel::Ring3,
                ),
                user_data_selector: SegmentSelector::new(
                    user_data_selector.0 >> 3,
                    PrivilegeLevel::Ring3,
                ),
                tss_selector,
            },
        )
    };
}

struct Selectors {
    code_selector: SegmentSelector,
    data_selector: SegmentSelector,
    user_code_selector: SegmentSelector,
    user_data_selector: SegmentSelector,
    tss_selector: SegmentSelector,
}

pub fn init() {
    use x86_64::instructions::tables::load_tss;
    use x86_64::instructions::segmentation::{CS, DS, ES, FS, GS, SS, Segment};

    unsafe {
        let stack_start = core::ptr::addr_of_mut!(INTERRUPT_STACK.0).cast::<u8>();
        let stack_end = VirtAddr::from_ptr(stack_start) + INTERRUPT_STACK_SIZE;
        (*TSS.0.get()).interrupt_stack_table[DOUBLE_FAULT_IST_INDEX as usize] = stack_end;
    }
    GDT.0.load();
    unsafe {
        CS::set_reg(GDT.1.code_selector);
        DS::set_reg(GDT.1.data_selector);
        ES::set_reg(GDT.1.data_selector);
        FS::set_reg(GDT.1.data_selector);
        GS::set_reg(GDT.1.data_selector);
        SS::set_reg(GDT.1.data_selector);
        load_tss(GDT.1.tss_selector);
    }
}

pub fn set_kernel_stack(stack_top: VirtAddr) {
    x86_64::instructions::interrupts::without_interrupts(|| unsafe {
        (*TSS.0.get()).privilege_stack_table[0] = stack_top;
    });
}

pub fn user_code_selector() -> u16 {
    GDT.1.user_code_selector.0
}

pub fn user_data_selector() -> u16 {
    GDT.1.user_data_selector.0
}
