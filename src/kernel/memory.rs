//! Memory Management

use bootloader::BootInfo;
use x86_64::{
    structures::paging::{FrameAllocator, Mapper, OffsetPageTable, Page, PageTable, PhysFrame, Size4KiB},
    PhysAddr, VirtAddr,
};
use x86_64::structures::paging::mapper::MapToError;
use x86_64::structures::paging::page_table::PageTableFlags;
use linked_list_allocator::LockedHeap;

pub const HEAP_START: usize = 0x_4444_4444_0000;
pub const HEAP_SIZE: usize = 100 * 1024; // 100 KiB

#[global_allocator]
static ALLOCATOR: LockedHeap = LockedHeap::empty();

pub fn init(boot_info: &'static BootInfo) {
    let mut frame_allocator = unsafe { BootInfoFrameAllocator::init(&boot_info.memory_map) };
    let mut mapper = unsafe { memory::init(boot_info) };
    
    alloc::heap::init(&ALLOCATOR, HEAP_START, HEAP_SIZE);
}

mod frame_allocator;
mod heap;
mod virtual_memory;

pub use frame_allocator::BootInfoFrameAllocator;
pub use heap::init as init_heap;
pub use virtual_memory::{create_example_mapping, translate_addr};