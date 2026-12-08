// NebulaOS - A hobby operating system
// Copyright (C) 2026 NebulaJapanese-1221 <nebulajapanese@gmail.com>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

use core::arch::asm;
use core::ptr;

use super::frame_allocator::FrameAllocator;

pub const KERNEL_HEAP_START: u64 = 0xFFFF_8000_0000_0000;
pub const KERNEL_HEAP_SIZE: usize = 1024 * 1024;
pub const PAGE_SIZE: u64 = 4096;
const PAGE_COUNT: usize = KERNEL_HEAP_SIZE / PAGE_SIZE as usize;
pub const PAGE_TABLE_ADDRESS_MASK: u64 = 0x000F_FFFF_FFFF_F000;
pub const PRESENT_WRITABLE: u64 = 0x003;
pub const USER_ACCESSIBLE: u64 = 0x004;

pub struct VirtualMemory {
    pub pml4: *mut u64,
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
            if self.map_frame(virtual_address, frame, frames).is_none() {
                return false;
            }
        }
        true
    }

    pub fn map_frame(
        &mut self,
        virtual_address: u64,
        physical_address: u64,
        frames: &mut FrameAllocator<'_>,
    ) -> Option<()> {
        if virtual_address % PAGE_SIZE != 0 || physical_address % PAGE_SIZE != 0 {
            return None;
        }
        unsafe { self.map_page(virtual_address, physical_address, frames, PRESENT_WRITABLE) }
    }

    pub fn map_user_frame(
        &mut self,
        virtual_address: u64,
        physical_address: u64,
        frames: &mut FrameAllocator<'_>,
    ) -> Option<()> {
        if virtual_address % PAGE_SIZE != 0
            || physical_address % PAGE_SIZE != 0
            || virtual_address < 0x0000_4000_0000_0000
            || virtual_address >= 0x0000_8000_0000_0000
        {
            return None;
        }
        unsafe { self.map_page(virtual_address, physical_address, frames, PRESENT_WRITABLE | USER_ACCESSIBLE) }
    }

    pub fn is_user_range_mapped(&self, address: u64, length: usize) -> bool {
        let Some(end) = address.checked_add(length as u64) else { return false };
        if address < 0x0000_4000_0000_0000 || end > 0x0000_8000_0000_0000 || end < address {
            return false;
        }
        if length == 0 {
            return true;
        }
        let first = address & !(PAGE_SIZE - 1);
        let last = (end - 1) & !(PAGE_SIZE - 1);
        let mut page = first;
        loop {
            if !unsafe { self.is_user_page_mapped(page) } {
                return false;
            }
            if page == last {
                return true;
            }
            page += PAGE_SIZE;
        }
    }

    unsafe fn is_user_page_mapped(&self, virtual_address: u64) -> bool {
        let pml4_index = ((virtual_address >> 39) & 0x1FF) as usize;
        let pdpt_index = ((virtual_address >> 30) & 0x1FF) as usize;
        let pd_index = ((virtual_address >> 21) & 0x1FF) as usize;
        let pt_index = ((virtual_address >> 12) & 0x1FF) as usize;
        let Some(pdpt) = table_from_entry(self.pml4.add(pml4_index)) else { return false };
        let Some(directory) = table_from_entry(pdpt.add(pdpt_index)) else { return false };
        let Some(table) = table_from_entry(directory.add(pd_index)) else { return false };
        let flags = ptr::read_volatile(table.add(pt_index));
        flags & 0x005 == 0x005
    }

    pub fn unmap_page(&mut self, virtual_address: u64, frames: &mut FrameAllocator<'_>) -> Result<u64, ()> {
        if virtual_address % PAGE_SIZE != 0 {
            return Err(());
        }
        let physical = unsafe { self.unmap_page_inner(virtual_address) }.ok_or(())?;
        frames.deallocate_frame(physical).map_err(|_| ())?;
        Ok(physical)
    }

    unsafe fn unmap_page_inner(&mut self, virtual_address: u64) -> Option<u64> {
        let pml4_index = ((virtual_address >> 39) & 0x1FF) as usize;
        let pdpt_index = ((virtual_address >> 30) & 0x1FF) as usize;
        let pd_index = ((virtual_address >> 21) & 0x1FF) as usize;
        let pt_index = ((virtual_address >> 12) & 0x1FF) as usize;
        let pdpt = table_from_entry(self.pml4.add(pml4_index))?;
        let directory = table_from_entry(pdpt.add(pdpt_index))?;
        let table = table_from_entry(directory.add(pd_index))?;
        let entry = table.add(pt_index);
        let old = ptr::read_volatile(entry);
        if old & 1 == 0 {
            return None;
        }
        ptr::write_volatile(entry, 0);
        asm!("invlpg [{}]", in(reg) virtual_address, options(nostack, preserves_flags));
        Some(old & PAGE_TABLE_ADDRESS_MASK)
    }

    unsafe fn map_page(
        &mut self,
        virtual_address: u64,
        physical_address: u64,
        frames: &mut FrameAllocator<'_>,
        leaf_flags: u64,
    ) -> Option<()> {
        let pml4_index = ((virtual_address >> 39) & 0x1FF) as usize;
        let pdpt_index = ((virtual_address >> 30) & 0x1FF) as usize;
        let pd_index = ((virtual_address >> 21) & 0x1FF) as usize;
        let pt_index = ((virtual_address >> 12) & 0x1FF) as usize;

        let user = leaf_flags & USER_ACCESSIBLE != 0;
        let pdpt = child_table(self.pml4.add(pml4_index), frames, user)?;
        let page_directory = child_table(pdpt.add(pdpt_index), frames, user)?;
        let page_table = child_table(page_directory.add(pd_index), frames, user)?;
        ptr::write_volatile(
            page_table.add(pt_index),
            (physical_address & PAGE_TABLE_ADDRESS_MASK) | leaf_flags,
        );
        asm!("invlpg [{}]", in(reg) virtual_address, options(nostack, preserves_flags));
        Some(())
    }
}

unsafe fn child_table(entry: *mut u64, frames: &mut FrameAllocator<'_>, user: bool) -> Option<*mut u64> {
    let value = ptr::read_volatile(entry);
    if value & 1 != 0 {
        if user && value & USER_ACCESSIBLE == 0 {
            ptr::write_volatile(entry, value | USER_ACCESSIBLE);
        }
        return Some((value & PAGE_TABLE_ADDRESS_MASK) as *mut u64);
    }

    let frame = frames.allocate_frame()?;
    ptr::write_bytes(frame as *mut u8, 0, PAGE_SIZE as usize);
    ptr::write_volatile(entry, frame | PRESENT_WRITABLE | if user { USER_ACCESSIBLE } else { 0 });
    Some(frame as *mut u64)
}

unsafe fn table_from_entry(entry: *mut u64) -> Option<*mut u64> {
    let value = ptr::read_volatile(entry);
    (value & 1 != 0).then_some((value & PAGE_TABLE_ADDRESS_MASK) as *mut u64)
}