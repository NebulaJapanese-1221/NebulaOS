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

use core::alloc::{GlobalAlloc, Layout};
use core::mem::{align_of, size_of};
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

const ALLOCATION_MAGIC: u64 = 0x4E45_4255_4845_4150;

#[repr(C)]
struct FreeBlock {
    size: usize,
    next: *mut FreeBlock,
}

#[repr(C)]
struct AllocationHeader {
    magic: u64,
    block_start: usize,
    block_size: usize,
}

pub struct KernelHeapAllocator {
    head: AtomicPtr<FreeBlock>,
    start: AtomicUsizeCompat,
    end: AtomicUsizeCompat,
    locked: AtomicBool,
}

struct AtomicUsizeCompat(core::sync::atomic::AtomicUsize);

impl AtomicUsizeCompat {
    const fn new(value: usize) -> Self {
        Self(core::sync::atomic::AtomicUsize::new(value))
    }

    fn load(&self, order: Ordering) -> usize {
        self.0.load(order)
    }

    fn store(&self, value: usize, order: Ordering) {
        self.0.store(value, order);
    }
}

impl KernelHeapAllocator {
    pub const fn new() -> Self {
        Self {
            head: AtomicPtr::new(ptr::null_mut()),
            start: AtomicUsizeCompat::new(0),
            end: AtomicUsizeCompat::new(0),
            locked: AtomicBool::new(false),
        }
    }

    pub unsafe fn initialize(&self, start: usize, size: usize) {
        let start = align_up(start, align_of::<FreeBlock>());
        let end = start.saturating_add(size) & !(align_of::<FreeBlock>() - 1);
        if end.saturating_sub(start) < size_of::<FreeBlock>() {
            return;
        }
        let first = start as *mut FreeBlock;
        ptr::write(first, FreeBlock { size: end - start, next: ptr::null_mut() });
        self.start.store(start, Ordering::Release);
        self.end.store(end, Ordering::Release);
        self.head.store(first, Ordering::Release);
    }

    fn lock(&self) -> HeapGuard<'_> {
        while self.locked.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
            core::hint::spin_loop();
        }
        HeapGuard(&self.locked)
    }

    unsafe fn insert_free_block(&self, start: usize, size: usize) {
        if size < size_of::<FreeBlock>() {
            return;
        }
        let mut previous: *mut FreeBlock = ptr::null_mut();
        let mut current = self.head.load(Ordering::Relaxed);
        while !current.is_null() && (current as usize) < start {
            previous = current;
            current = (*current).next;
        }

        if !previous.is_null() {
            let previous_end = previous as usize + (*previous).size;
            if previous_end == start {
                (*previous).size += size;
                if !current.is_null() && previous as usize + (*previous).size == current as usize {
                    (*previous).size += (*current).size;
                    (*previous).next = (*current).next;
                }
                return;
            }
        }

        let mut inserted_size = size;
        let mut next = current;
        if !current.is_null() && start + inserted_size == current as usize {
            inserted_size += (*current).size;
            next = (*current).next;
        }

        let block = start as *mut FreeBlock;
        ptr::write(block, FreeBlock { size: inserted_size, next });
        if previous.is_null() {
            self.head.store(block, Ordering::Relaxed);
        } else {
            (*previous).next = block;
        }
    }
}

struct HeapGuard<'a>(&'a AtomicBool);

impl Drop for HeapGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

unsafe impl GlobalAlloc for KernelHeapAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _guard = self.lock();
        let heap_start = self.start.load(Ordering::Acquire);
        let heap_end = self.end.load(Ordering::Acquire);
        if heap_start == 0 || heap_end == 0 {
            return ptr::null_mut();
        }

        let header_size = size_of::<AllocationHeader>();
        let mut previous: *mut FreeBlock = ptr::null_mut();
        let mut current = self.head.load(Ordering::Relaxed);
        while !current.is_null() {
            let block_start = current as usize;
            let block_size = (*current).size;
            let block_end = block_start.saturating_add(block_size);
            let user_min = block_start.saturating_add(header_size);
            let user = align_up(user_min, layout.align());
            let allocation_end = user.saturating_add(layout.size().max(1));
            if allocation_end <= block_end {
                let header_address = user - header_size;
                let prefix_size = header_address - block_start;
                let keep_prefix = prefix_size >= size_of::<FreeBlock>();
                let suffix_start = user.saturating_add(layout.size().max(1));
                let keep_suffix = block_end.saturating_sub(suffix_start) >= size_of::<FreeBlock>();
                let next = (*current).next;
                if previous.is_null() {
                    self.head.store(next, Ordering::Relaxed);
                } else {
                    (*previous).next = next;
                }

                if keep_prefix {
                    self.insert_free_block(block_start, prefix_size);
                }
                if keep_suffix {
                    self.insert_free_block(suffix_start, block_end - suffix_start);
                }

                let reserved_end = if keep_suffix { suffix_start } else { block_end };
                let reserved_start = if keep_prefix { header_address } else { block_start };
                let header = (user - header_size) as *mut AllocationHeader;
                ptr::write(header, AllocationHeader {
                    magic: ALLOCATION_MAGIC,
                    block_start: reserved_start,
                    block_size: reserved_end.saturating_sub(reserved_start),
                });
                return user as *mut u8;
            }
            previous = current;
            current = (*current).next;
        }
        ptr::null_mut()
    }

    unsafe fn dealloc(&self, pointer: *mut u8, _layout: Layout) {
        if pointer.is_null() {
            return;
        }
        let _guard = self.lock();
        let header = pointer.sub(size_of::<AllocationHeader>()).cast::<AllocationHeader>();
        let allocation = ptr::read(header);
        if allocation.magic != ALLOCATION_MAGIC {
            return;
        }
        ptr::write(ptr::addr_of_mut!((*header).magic), 0);
        let heap_start = self.start.load(Ordering::Acquire);
        let heap_end = self.end.load(Ordering::Acquire);
        let block_end = allocation.block_start.saturating_add(allocation.block_size);
        if allocation.block_start < heap_start || block_end > heap_end || block_end < allocation.block_start {
            return;
        }
        self.insert_free_block(allocation.block_start, allocation.block_size);
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let allocation = self.alloc(layout);
        if !allocation.is_null() {
            ptr::write_bytes(allocation, 0, layout.size());
        }
        allocation
    }
}

fn align_up(value: usize, alignment: usize) -> usize {
    value.saturating_add(alignment - 1) & !(alignment - 1)
}
