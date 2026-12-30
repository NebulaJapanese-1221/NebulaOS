use x86_64::structures::paging::{Mapper, OffsetPageTable, Page, PageTable, PageTableFlags, PhysFrame, Size4KiB};
use x86_64::{PhysAddr, VirtAddr};

// NOTE: This static is mutable but it'll be changed only once during initialization
static mut PHYS_MEM_OFFSET: u64 = 0;

pub fn init() {
    unsafe { PHYS_MEM_OFFSET = 0; }
    let _mapper = unsafe { mapper(VirtAddr::new(PHYS_MEM_OFFSET)) };
}

pub fn phys_to_virt(addr: PhysAddr) -> VirtAddr {
    VirtAddr::new(addr.as_u64() + unsafe { PHYS_MEM_OFFSET })
}

pub fn virt_to_phys(addr: VirtAddr) -> Option<PhysAddr> {
    let mut mapper = unsafe { mapper(VirtAddr::new(PHYS_MEM_OFFSET)) };
    let page = Page::<Size4KiB>::containing_address(addr);
    mapper.translate_page(page).ok().map(|frame| frame.start_address() + u64::from(addr.page_offset()))
}

pub unsafe fn mapper(physical_memory_offset: VirtAddr) -> OffsetPageTable<'static> {
    let level_4_table = active_level_4_table(physical_memory_offset);
    OffsetPageTable::new(level_4_table, physical_memory_offset)
}

unsafe fn active_level_4_table(physical_memory_offset: VirtAddr) -> &'static mut PageTable {
    use x86_64::registers::control::Cr3;

    let (level_4_table_frame, _) = Cr3::read();

    let phys = level_4_table_frame.start_address();
    let virt = physical_memory_offset + phys.as_u64();
    let page_table_ptr: *mut PageTable = virt.as_mut_ptr();

    &mut *page_table_ptr // unsafe
}
