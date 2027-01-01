use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use multiboot2::{BootInformation, BootInformationHeader, MemoryAreaType};
use spin::Mutex;
use x86_64::structures::paging::{
    Mapper, OffsetPageTable, Page, PageTable, PageTableFlags, PhysFrame, Size4KiB,
};
use x86_64::{PhysAddr, VirtAddr};

const PAGE_SIZE: u64 = 4096;
const HUGE_PAGE_SIZE: u64 = 1 << 21;
const GIGABYTE: u64 = 1 << 30;
pub const MAX_PHYSICAL_ADDRESS: u64 = 1 << 36;
const BOOT_IDENTITY_MAP_LIMIT: u64 = 1 << 32;
const FRAME_COUNT: usize = (MAX_PHYSICAL_ADDRESS / PAGE_SIZE) as usize;
const BITMAP_WORDS: usize = FRAME_COUNT.div_ceil(u64::BITS as usize);
const PHYSICAL_MEMORY_OFFSET: u64 = 0xFFFF_8000_0000_0000;
const DIRECT_MAP_PML4_INDEX: usize = 256;
const DIRECT_MAP_PDPT_ENTRIES: usize = (MAX_PHYSICAL_ADDRESS / GIGABYTE) as usize;
const HUGE_PAGES_PER_GIGABYTE: usize = (GIGABYTE / HUGE_PAGE_SIZE) as usize;
pub const USER_CODE_BASE: u64 = 0x0000_4000_0000_0000;
const USER_STACK_BASE: u64 = USER_CODE_BASE + 0x10_0000;
const MAX_USER_CODE_SIZE: usize = 1 << 20;

static FRAME_ALLOCATOR: Mutex<Option<FrameAllocator>> = Mutex::new(None);
static MEMORY_INITIALIZED: AtomicBool = AtomicBool::new(false);

pub struct UserAddressSpace {
    pub root_frame: PhysFrame<Size4KiB>,
    pub entry_point: VirtAddr,
    pub stack_pointer: VirtAddr,
}

struct FrameAllocator {
    managed_bitmap: Vec<u64>,
    free_bitmap: Vec<u64>,
    next_word: usize,
    free_count: usize,
}

impl FrameAllocator {
    fn empty() -> Self {
        Self {
            managed_bitmap: vec![0; BITMAP_WORDS],
            free_bitmap: vec![0; BITMAP_WORDS],
            next_word: 0,
            free_count: 0,
        }
    }

    fn mark_available(&mut self, start: u64, end: u64) {
        let start = align_up(start).min(MAX_PHYSICAL_ADDRESS);
        let end = (end.min(MAX_PHYSICAL_ADDRESS) / PAGE_SIZE) * PAGE_SIZE;
        if start >= end {
            return;
        }

        let start_frame = (start / PAGE_SIZE) as usize;
        let end_frame = (end / PAGE_SIZE) as usize;
        set_bitmap_range(&mut self.managed_bitmap, start_frame, end_frame, true);
        set_bitmap_range(&mut self.free_bitmap, start_frame, end_frame, true);
    }

    fn reserve(&mut self, start: u64, end: u64) {
        let first_frame = (start / PAGE_SIZE) as usize;
        let end_frame = align_up(end).min(MAX_PHYSICAL_ADDRESS) as usize / PAGE_SIZE as usize;
        set_bitmap_range(
            &mut self.managed_bitmap,
            first_frame.min(FRAME_COUNT),
            end_frame.min(FRAME_COUNT),
            false,
        );
        set_bitmap_range(
            &mut self.free_bitmap,
            first_frame.min(FRAME_COUNT),
            end_frame.min(FRAME_COUNT),
            false,
        );
    }

    fn recount(&mut self) {
        self.free_count = self.free_bitmap.iter().map(|word| word.count_ones() as usize).sum();
    }

    fn allocate(&mut self) -> Option<PhysFrame<Size4KiB>> {
        self.allocate_below(MAX_PHYSICAL_ADDRESS)
    }

    fn allocate_below(&mut self, address_limit: u64) -> Option<PhysFrame<Size4KiB>> {
        if self.free_count == 0 {
            return None;
        }

        let frame_count = (address_limit.min(MAX_PHYSICAL_ADDRESS) / PAGE_SIZE) as usize;
        let frame_index =
            take_free_frame(&mut self.free_bitmap, frame_count, &mut self.next_word)?;
        self.free_count -= 1;
        let address = frame_index as u64 * PAGE_SIZE;
        Some(PhysFrame::containing_address(PhysAddr::new(address)))
    }

    fn deallocate(&mut self, frame: PhysFrame<Size4KiB>) -> Result<(), &'static str> {
        let address = frame.start_address().as_u64();
        if address >= MAX_PHYSICAL_ADDRESS || address % PAGE_SIZE != 0 {
            return Err("physical frame is outside the managed address range");
        }

        let frame_index = (address / PAGE_SIZE) as usize;
        free_bitmap_frame(&self.managed_bitmap, &mut self.free_bitmap, frame_index)?;
        self.free_count += 1;
        self.next_word = frame_index / u64::BITS as usize;
        Ok(())
    }
}

fn set_bitmap_range(bitmap: &mut [u64], start: usize, end: usize, value: bool) {
    let max_frames = bitmap.len() * u64::BITS as usize;
    for frame_index in start.min(max_frames)..end.min(max_frames) {
        let word_index = frame_index / u64::BITS as usize;
        let bit = 1 << (frame_index % u64::BITS as usize);
        if value {
            bitmap[word_index] |= bit;
        } else {
            bitmap[word_index] &= !bit;
        }
    }
}

fn take_free_frame(bitmap: &mut [u64], frame_count: usize, next_word: &mut usize) -> Option<usize> {
    if bitmap.is_empty() {
        return None;
    }
    for offset in 0..bitmap.len() {
        let word_index = (*next_word + offset) % bitmap.len();
        let word = bitmap[word_index];
        if word == 0 {
            continue;
        }

        let bit_index = word.trailing_zeros() as usize;
        let frame_index = word_index * u64::BITS as usize + bit_index;
        if frame_index >= frame_count {
            continue;
        }
        bitmap[word_index] &= !(1 << bit_index);
        *next_word = (word_index + 1) % bitmap.len();
        return Some(frame_index);
    }
    None
}

fn free_bitmap_frame(
    managed_bitmap: &[u64],
    free_bitmap: &mut [u64],
    frame_index: usize,
) -> Result<(), &'static str> {
    if frame_index >= managed_bitmap.len() * u64::BITS as usize {
        return Err("physical frame is outside the managed address range");
    }
    let word_index = frame_index / u64::BITS as usize;
    let bit = 1 << (frame_index % u64::BITS as usize);
    if managed_bitmap[word_index] & bit == 0 {
        return Err("physical frame is reserved or unavailable");
    }
    if free_bitmap[word_index] & bit != 0 {
        return Err("physical frame is already free");
    }
    free_bitmap[word_index] |= bit;
    Ok(())
}

pub fn init(boot_info_address: u64) -> Result<(), &'static str> {
    if MEMORY_INITIALIZED.load(Ordering::Acquire) {
        return Err("physical memory manager was already initialized");
    }

    let boot_info_ptr = usize::try_from(boot_info_address)
        .map_err(|_| "Multiboot information address is not representable")?
        as *const BootInformationHeader;
    let boot_info = unsafe { BootInformation::load(boot_info_ptr) }
        .map_err(|_| "Multiboot information is invalid")?;
    let memory_map = boot_info
        .memory_map_tag()
        .ok_or("GRUB did not provide a physical memory map")?;

    let mut allocator = FrameAllocator::empty();
    for area in memory_map.memory_areas() {
        if MemoryAreaType::from(area.typ()) == MemoryAreaType::Available {
            allocator.mark_available(area.start_address(), area.end_address());
        }
    }
    for area in memory_map.memory_areas() {
        if MemoryAreaType::from(area.typ()) != MemoryAreaType::Available {
            allocator.reserve(area.start_address(), area.end_address());
        }
    }

    allocator.reserve(0, 0x10_0000);
    extern "C" {
        static _kernel_start: u8;
        static _kernel_end: u8;
    }
    let kernel_start = core::ptr::addr_of!(_kernel_start) as u64;
    let kernel_end = core::ptr::addr_of!(_kernel_end) as u64;
    allocator.reserve(kernel_start, kernel_end);

    let boot_info_start = boot_info.start_address() as u64;
    let boot_info_end = boot_info.end_address() as u64;
    allocator.reserve(boot_info_start, boot_info_end);
    for module in boot_info.module_tags() {
        allocator.reserve(
            u64::from(module.start_address()),
            u64::from(module.end_address()),
        );
    }

    let mut framebuffer_range = None;
    if let Some(framebuffer_tag) = boot_info.framebuffer_tag() {
        let framebuffer_tag =
            framebuffer_tag.map_err(|_| "GRUB provided an unknown framebuffer type")?;
        let framebuffer_size = u64::from(framebuffer_tag.pitch())
            .checked_mul(u64::from(framebuffer_tag.height()))
            .ok_or("framebuffer size overflows")?;
        let framebuffer_end = framebuffer_tag
            .address()
            .checked_add(framebuffer_size)
            .ok_or("framebuffer address overflows")?;
        if framebuffer_end > MAX_PHYSICAL_ADDRESS {
            return Err("framebuffer is outside the kernel's mapped physical address range");
        }
        allocator.reserve(framebuffer_tag.address(), framebuffer_end);
        framebuffer_range = Some((framebuffer_tag.address(), framebuffer_end));
    }

    allocator.recount();
    if allocator.free_count == 0 {
        return Err("physical memory map contains no usable frames");
    }

    install_physical_memory_map(&mut allocator)?;
    crate::serial_print!(
        "Physical memory: {} free frames ({} GiB direct-map limit)\n",
        allocator.free_count,
        MAX_PHYSICAL_ADDRESS / GIGABYTE
    );
    *FRAME_ALLOCATOR.lock() = Some(allocator);
    MEMORY_INITIALIZED.store(true, Ordering::Release);
    if let Some((start, end)) = framebuffer_range {
        map_mmio_range(start, end)?;
    }
    Ok(())
}

fn install_physical_memory_map(allocator: &mut FrameAllocator) -> Result<(), &'static str> {
    use x86_64::registers::control::Cr3;
    use x86_64::structures::paging::PageTableFlags;

    let pdpt_frame = allocator
        .allocate_below(BOOT_IDENTITY_MAP_LIMIT)
        .ok_or("not enough low memory for the physical memory map")?;
    let pdpt_ptr = pdpt_frame.start_address().as_u64() as *mut PageTable;
    let pdpt = unsafe { &mut *pdpt_ptr };
    pdpt.zero();

    let huge_page_flags =
        PageTableFlags::PRESENT | PageTableFlags::WRITABLE | PageTableFlags::HUGE_PAGE;
    let table_flags = PageTableFlags::PRESENT | PageTableFlags::WRITABLE;
    for pdpt_index in 0..DIRECT_MAP_PDPT_ENTRIES {
        let directory_frame = allocator
            .allocate_below(BOOT_IDENTITY_MAP_LIMIT)
            .ok_or("not enough low memory for the physical memory map")?;
        let directory_ptr = directory_frame.start_address().as_u64() as *mut PageTable;
        let directory = unsafe { &mut *directory_ptr };
        directory.zero();

        for page_index in 0..HUGE_PAGES_PER_GIGABYTE {
            let physical_address = pdpt_index as u64 * GIGABYTE
                + page_index as u64 * HUGE_PAGE_SIZE;
            directory[page_index].set_addr(PhysAddr::new(physical_address), huge_page_flags);
        }
        pdpt[pdpt_index].set_frame(directory_frame, table_flags);
    }

    let (root_frame, _) = Cr3::read();
    let root_ptr = root_frame.start_address().as_u64() as *mut PageTable;
    let root = unsafe { &mut *root_ptr };
    root[DIRECT_MAP_PML4_INDEX].set_frame(pdpt_frame, table_flags);

    unsafe {
        Cr3::write(root_frame, Cr3::read().1);
    }
    Ok(())
}

pub fn allocate_frame() -> Option<PhysFrame<Size4KiB>> {
    x86_64::instructions::interrupts::without_interrupts(|| {
        FRAME_ALLOCATOR.lock().as_mut()?.allocate()
    })
}

pub fn allocate_frame_below(address_limit: u64) -> Option<PhysFrame<Size4KiB>> {
    x86_64::instructions::interrupts::without_interrupts(|| {
        FRAME_ALLOCATOR
            .lock()
            .as_mut()?
            .allocate_below(address_limit)
    })
}

pub fn map_mmio(physical_address: u64) -> Result<(), &'static str> {
    if physical_address >= MAX_PHYSICAL_ADDRESS {
        return Err("MMIO address is outside the physical memory map");
    }

    x86_64::instructions::interrupts::without_interrupts(|| {
        map_mmio_page(physical_address)?;
        x86_64::instructions::tlb::flush_all();
        Ok(())
    })
}

pub fn map_mmio_range(start: u64, end: u64) -> Result<(), &'static str> {
    if start >= end || end > MAX_PHYSICAL_ADDRESS {
        return Err("MMIO range is outside the physical memory map");
    }
    x86_64::instructions::interrupts::without_interrupts(|| {
        let mut address = align_down(start);
        while address < end {
            map_mmio_page(address)?;
            address += PAGE_SIZE;
        }
        x86_64::instructions::tlb::flush_all();
        Ok(())
    })
}

fn map_mmio_page(physical_address: u64) -> Result<(), &'static str> {
    let (root_frame, _) = x86_64::registers::control::Cr3::read();
    let root = unsafe { &mut *phys_to_virt(root_frame.start_address()).as_mut_ptr::<PageTable>() };
    let pdpt_frame = root[DIRECT_MAP_PML4_INDEX]
        .frame()
        .map_err(|_| "physical memory direct map is not initialized")?;
    let pdpt = unsafe { &mut *phys_to_virt(pdpt_frame.start_address()).as_mut_ptr::<PageTable>() };
    let pdpt_index = (physical_address / GIGABYTE) as usize;
    let pd_frame = pdpt[pdpt_index]
        .frame()
        .map_err(|_| "physical memory direct-map directory is missing")?;
    let pd = unsafe { &mut *phys_to_virt(pd_frame.start_address()).as_mut_ptr::<PageTable>() };
    let pd_index = ((physical_address % GIGABYTE) / HUGE_PAGE_SIZE) as usize;

    if pd[pd_index]
        .flags()
        .contains(PageTableFlags::HUGE_PAGE)
    {
        let page_table_frame = FRAME_ALLOCATOR
            .lock()
            .as_mut()
            .ok_or("physical memory manager is not initialized")?
            .allocate()
            .ok_or("physical memory is exhausted while mapping MMIO")?;
        let page_table = unsafe {
            &mut *phys_to_virt(page_table_frame.start_address()).as_mut_ptr::<PageTable>()
        };
        page_table.zero();

        let huge_base = pd[pd_index].addr().as_u64();
        let normal_flags = PageTableFlags::PRESENT | PageTableFlags::WRITABLE;
        for page_index in 0..512 {
            let page_address = huge_base + page_index as u64 * PAGE_SIZE;
            page_table[page_index].set_addr(PhysAddr::new(page_address), normal_flags);
        }
        pd[pd_index].set_frame(
            page_table_frame,
            PageTableFlags::PRESENT | PageTableFlags::WRITABLE,
        );
    }

    let page_table_frame = pd[pd_index]
        .frame()
        .map_err(|_| "MMIO direct-map page table is missing")?;
    let page_table =
        unsafe { &mut *phys_to_virt(page_table_frame.start_address()).as_mut_ptr::<PageTable>() };
    let page_index = ((physical_address % HUGE_PAGE_SIZE) / PAGE_SIZE) as usize;
    let flags = page_table[page_index].flags()
        | PageTableFlags::NO_CACHE
        | PageTableFlags::WRITE_THROUGH;
    page_table[page_index].set_flags(flags);
    Ok(())
}

pub fn deallocate_frame(frame: PhysFrame<Size4KiB>) -> Result<(), &'static str> {
    x86_64::instructions::interrupts::without_interrupts(|| {
        FRAME_ALLOCATOR
            .lock()
            .as_mut()
            .ok_or("physical memory manager is not initialized")?
            .deallocate(frame)
    })
}

pub fn free_frame_count() -> Result<usize, &'static str> {
    x86_64::instructions::interrupts::without_interrupts(|| {
        FRAME_ALLOCATOR
            .lock()
            .as_ref()
            .map(|allocator| allocator.free_count)
            .ok_or("physical memory manager is not initialized")
    })
}

pub fn create_user_address_space(code: &[u8]) -> Result<UserAddressSpace, &'static str> {
    if code.is_empty() || code.len() > MAX_USER_CODE_SIZE {
        return Err("user program size must be between 1 byte and 1 MiB");
    }

    let root_frame = allocate_frame().ok_or("physical memory is exhausted")?;
    let root_table = phys_to_virt(root_frame.start_address()).as_mut_ptr::<PageTable>();
    let (kernel_root_frame, _) = x86_64::registers::control::Cr3::read();
    let kernel_root = phys_to_virt(kernel_root_frame.start_address()).as_ptr::<PageTable>();
    unsafe {
        core::ptr::copy_nonoverlapping(kernel_root, root_table, 1);
    }

    let mut mapper =
        unsafe { OffsetPageTable::new(&mut *root_table, VirtAddr::new(PHYSICAL_MEMORY_OFFSET)) };
    let mut page_table_allocator = PageTableFrameAllocator;

    for (page_index, chunk) in code.chunks(PAGE_SIZE as usize).enumerate() {
        let frame = allocate_frame().ok_or("physical memory is exhausted")?;
        let frame_ptr = phys_to_virt(frame.start_address()).as_mut_ptr::<u8>();
        unsafe {
            core::ptr::write_bytes(frame_ptr, 0, PAGE_SIZE as usize);
            core::ptr::copy_nonoverlapping(chunk.as_ptr(), frame_ptr, chunk.len());
        }
        let page_address = USER_CODE_BASE + page_index as u64 * PAGE_SIZE;
        let page = Page::containing_address(VirtAddr::new(page_address));
        unsafe {
            mapper
                .map_to(
                    page,
                    frame,
                    PageTableFlags::PRESENT | PageTableFlags::USER_ACCESSIBLE,
                    &mut page_table_allocator,
                )
                .map_err(|_| "failed to map user program memory")?
                .flush();
        }
    }

    let stack_frame = allocate_frame().ok_or("physical memory is exhausted")?;
    unsafe {
        core::ptr::write_bytes(
            phys_to_virt(stack_frame.start_address()).as_mut_ptr::<u8>(),
            0,
            PAGE_SIZE as usize,
        );
    }
    let stack_page = Page::containing_address(VirtAddr::new(USER_STACK_BASE));
    unsafe {
        mapper
            .map_to(
                stack_page,
                stack_frame,
                PageTableFlags::PRESENT
                    | PageTableFlags::WRITABLE
                    | PageTableFlags::USER_ACCESSIBLE,
                &mut page_table_allocator,
            )
            .map_err(|_| "failed to map user stack memory")?
            .flush();
    }

    Ok(UserAddressSpace {
        root_frame,
        entry_point: VirtAddr::new(USER_CODE_BASE),
        stack_pointer: VirtAddr::new(USER_STACK_BASE + PAGE_SIZE),
    })
}

pub unsafe fn activate_address_space(root_frame: PhysFrame<Size4KiB>) {
    unsafe {
        x86_64::registers::control::Cr3::write(
            root_frame,
            x86_64::registers::control::Cr3Flags::empty(),
        );
    }
}

pub unsafe fn mapper(physical_memory_offset: VirtAddr) -> OffsetPageTable<'static> {
    let level_4_table = unsafe { active_level_4_table(physical_memory_offset) };
    OffsetPageTable::new(level_4_table, physical_memory_offset)
}

pub unsafe fn map_page(
    page: Page<Size4KiB>,
    frame: PhysFrame<Size4KiB>,
    flags: PageTableFlags,
) -> Result<(), x86_64::structures::paging::mapper::MapToError<Size4KiB>> {
    let mut mapper = unsafe { mapper(VirtAddr::new(PHYSICAL_MEMORY_OFFSET)) };
    let mut frame_allocator = PageTableFrameAllocator;
    unsafe {
        mapper
            .map_to(page, frame, flags, &mut frame_allocator)?
            .flush();
    }
    Ok(())
}

pub fn phys_to_virt(addr: PhysAddr) -> VirtAddr {
    VirtAddr::new(PHYSICAL_MEMORY_OFFSET + addr.as_u64())
}

pub fn virt_to_phys(addr: VirtAddr) -> Option<PhysAddr> {
    let mapper = unsafe { mapper(VirtAddr::new(PHYSICAL_MEMORY_OFFSET)) };
    let page = Page::<Size4KiB>::containing_address(addr);
    mapper
        .translate_page(page)
        .ok()
        .map(|frame| frame.start_address() + u64::from(addr.page_offset()))
}

struct PageTableFrameAllocator;

unsafe impl x86_64::structures::paging::FrameAllocator<Size4KiB> for PageTableFrameAllocator {
    fn allocate_frame(&mut self) -> Option<PhysFrame<Size4KiB>> {
        crate::memory::allocate_frame()
    }
}

unsafe fn active_level_4_table(physical_memory_offset: VirtAddr) -> &'static mut PageTable {
    use x86_64::registers::control::Cr3;

    let (level_4_table_frame, _) = Cr3::read();
    let virtual_address = physical_memory_offset + level_4_table_frame.start_address().as_u64();
    let page_table_ptr: *mut PageTable = virtual_address.as_mut_ptr();
    unsafe { &mut *page_table_ptr }
}

fn align_up(address: u64) -> u64 {
    address.saturating_add(PAGE_SIZE - 1) / PAGE_SIZE * PAGE_SIZE
}

fn align_down(address: u64) -> u64 {
    address / PAGE_SIZE * PAGE_SIZE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocation_skips_reserved_frames_and_deallocation_reuses_frames() {
        let mut managed = [0u64; 1];
        let mut free = [0u64; 1];
        set_bitmap_range(&mut managed, 1, 6, true);
        set_bitmap_range(&mut free, 1, 6, true);
        set_bitmap_range(&mut managed, 2, 3, false);
        set_bitmap_range(&mut free, 2, 3, false);
        let mut next_word = 0;

        let first = take_free_frame(&mut free, 64, &mut next_word).unwrap();
        let second = take_free_frame(&mut free, 64, &mut next_word).unwrap();
        assert_eq!((first, second), (1, 3));

        free_bitmap_frame(&managed, &mut free, first).unwrap();
        assert!(free_bitmap_frame(&managed, &mut free, first).is_err());
        assert_eq!(take_free_frame(&mut free, 64, &mut next_word), Some(first));
    }

    #[test]
    fn allocation_stays_within_the_managed_frame_count() {
        let mut free = [u64::MAX];
        let mut next_word = 0;
        assert_eq!(take_free_frame(&mut free, 3, &mut next_word), Some(0));
        assert_eq!(take_free_frame(&mut free, 3, &mut next_word), Some(1));
        assert_eq!(take_free_frame(&mut free, 3, &mut next_word), Some(2));
        assert_eq!(take_free_frame(&mut free, 3, &mut next_word), None);
    }

    #[test]
    fn allocator_tracks_and_allocates_frames_above_four_gibibytes() {
        let start = 1 << 32;
        let mut allocator = FrameAllocator::empty();
        allocator.mark_available(start, start + PAGE_SIZE);
        allocator.recount();

        assert!(allocator.allocate_below(BOOT_IDENTITY_MAP_LIMIT).is_none());
        let frame = allocator.allocate().unwrap();
        assert_eq!(frame.start_address().as_u64(), start);
        assert_eq!(allocator.free_count, 0);
    }
}
