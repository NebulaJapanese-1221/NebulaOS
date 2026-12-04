use core::arch::asm;
use core::ptr;

use super::frame_allocator::FrameAllocator;

pub const KERNEL_HEAP_START: u64 = 0xFFFF_8000_0000_0000;
pub const KERNEL_HEAP_SIZE: usize = 1024 * 1024;
const PAGE_SIZE: u64 = 4096;
const PAGE_COUNT: usize = KERNEL_HEAP_SIZE / PAGE_SIZE as usize;
const PAGE_TABLE_ADDRESS_MASK: u64 = 0x000F_FFFF_FFFF_F000;
const PRESENT_WRITABLE: u64 = 0x003;

pub struct VirtualMemory {
    pml4: *mut u64,
}

extern "C" {
    static mut boot_pml4: u8;
}

impl VirtualMemory {
    pub unsafe fn from_boot_tables() -> Self {
        Self { pml4: ptr::addr_of_mut!(boot_pml4).cast::<u64>() }
    }

    pub fn map_kernel_heap(&mut self, frames: &mut FrameAllocator<'_>) -> bool {
        for page_index in 0..PAGE_COUNT {
            let Some(frame) = frames.allocate_frame() else {
                return false;
            };
            let virtual_address = KERNEL_HEAP_START + page_index as u64 * PAGE_SIZE;
            if unsafe { self.map_page(virtual_address, frame, frames) }.is_none() {
                return false;
            }
        }
        true
    }

    unsafe fn map_page(
        &mut self,
        virtual_address: u64,
        physical_address: u64,
        frames: &mut FrameAllocator<'_>,
    ) -> Option<()> {
        let pml4_index = ((virtual_address >> 39) & 0x1FF) as usize;
        let pdpt_index = ((virtual_address >> 30) & 0x1FF) as usize;
        let pd_index = ((virtual_address >> 21) & 0x1FF) as usize;
        let pt_index = ((virtual_address >> 12) & 0x1FF) as usize;

        let pdpt = child_table(self.pml4.add(pml4_index), frames)?;
        let page_directory = child_table(pdpt.add(pdpt_index), frames)?;
        let page_table = child_table(page_directory.add(pd_index), frames)?;
        ptr::write_volatile(
            page_table.add(pt_index),
            (physical_address & PAGE_TABLE_ADDRESS_MASK) | PRESENT_WRITABLE,
        );
        asm!("invlpg [{}]", in(reg) virtual_address, options(nostack, preserves_flags));
        Some(())
    }
}

unsafe fn child_table(entry: *mut u64, frames: &mut FrameAllocator<'_>) -> Option<*mut u64> {
    let value = ptr::read_volatile(entry);
    if value & 1 != 0 {
        return Some((value & PAGE_TABLE_ADDRESS_MASK) as *mut u64);
    }

    let frame = frames.allocate_frame()?;
    ptr::write_bytes(frame as *mut u8, 0, PAGE_SIZE as usize);
    ptr::write_volatile(entry, frame | PRESENT_WRITABLE);
    Some(frame as *mut u64)
}