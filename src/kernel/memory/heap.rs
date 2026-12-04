use core::alloc::{GlobalAlloc, Layout};
use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

pub struct KernelHeapAllocator {
    next: AtomicUsize,
    end: AtomicUsize,
}

impl KernelHeapAllocator {
    pub const fn new() -> Self {
        Self { next: AtomicUsize::new(0), end: AtomicUsize::new(0) }
    }

    pub unsafe fn initialize(&self, start: usize, size: usize) {
        self.end.store(start.saturating_add(size), Ordering::Release);
        self.next.store(start, Ordering::Release);
    }
}

unsafe impl GlobalAlloc for KernelHeapAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let mut current = self.next.load(Ordering::Acquire);
        let end = self.end.load(Ordering::Acquire);
        if current == 0 || end == 0 {
            return ptr::null_mut();
        }

        loop {
            let Some(aligned) = current.checked_add(layout.align() - 1) else {
                return ptr::null_mut();
            };
            let aligned = aligned & !(layout.align() - 1);
            let Some(next) = aligned.checked_add(layout.size().max(1)) else {
                return ptr::null_mut();
            };
            if next > end {
                return ptr::null_mut();
            }
            match self.next.compare_exchange_weak(current, next, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return aligned as *mut u8,
                Err(observed) => current = observed,
            }
        }
    }

    unsafe fn dealloc(&self, _pointer: *mut u8, _layout: Layout) {}

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let allocation = self.alloc(layout);
        if !allocation.is_null() {
            ptr::write_bytes(allocation, 0, layout.size());
        }
        allocation
    }
}