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

use crate::kernel::memory::frame_allocator::FrameAllocator;
use crate::kernel::memory::virtual_memory::{VirtualMemory, PRESENT_WRITABLE, USER_ACCESSIBLE, PAGE_TABLE_ADDRESS_MASK, PAGE_SIZE};

pub const USER_ADDRESS_START: u64 = 0x0000_4000_0000_0000;
pub const USER_ADDRESS_END: u64 = USER_ADDRESS_START + 0x4000_0000;
const ELF_HEADER_SIZE: usize = 64;
const PROGRAM_HEADER_SIZE: usize = 56;
const MAX_PROCESSES: usize = 16;
const USER_STACK_PAGES: usize = 4;

pub const PROT_READ: u32 = 0x1;
pub const PROT_WRITE: u32 = 0x2;
pub const PROT_EXEC: u32 = 0x4;
pub const PROT_NONE: u32 = 0x0;

pub const MAP_SHARED: u32 = 0x01;
pub const MAP_PRIVATE: u32 = 0x02;
pub const MAP_ANONYMOUS: u32 = 0x20;
pub const MAP_FIXED: u32 = 0x10;
pub const MAP_FAILED: u64 = u64::MAX;

pub const SIG_DFL: u64 = 0;
pub const SIG_IGN: u64 = 1;
pub const SIG_ERR: u64 = u64::MAX;

pub const SIGHUP: u8 = 1;
pub const SIGINT: u8 = 2;
pub const SIGQUIT: u8 = 3;
pub const SIGILL: u8 = 4;
pub const SIGTRAP: u8 = 5;
pub const SIGABRT: u8 = 6;
pub const SIGBUS: u8 = 7;
pub const SIGFPE: u8 = 8;
pub const SIGKILL: u8 = 9;
pub const SIGUSR1: u8 = 10;
pub const SIGSEGV: u8 = 11;
pub const SIGUSR2: u8 = 12;
pub const SIGPIPE: u8 = 13;
pub const SIGALRM: u8 = 14;
pub const SIGTERM: u8 = 15;
pub const SIGCHLD: u8 = 17;
pub const SIGCONT: u8 = 18;
pub const SIGSTOP: u8 = 19;
pub const SIGTSTP: u8 = 20;
pub const SIGTTIN: u8 = 21;
pub const SIGTTOU: u8 = 22;
pub const MAX_SIGNALS: u8 = 32;

#[derive(Clone, Copy)]
pub struct LoadSegment {
    pub offset: u64,
    pub virtual_address: u64,
    pub file_size: u64,
    pub memory_size: u64,
    pub flags: u32,
}

pub struct ElfImage<'a> {
    bytes: &'a [u8],
    entry: u64,
    program_offset: usize,
    program_entry_size: usize,
    program_count: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub enum ProcessState {
    Empty,
    Ready,
    Running,
    Exited,
    Stopped,
}

#[derive(Clone, Copy)]
pub struct SigAction {
    pub handler: u64,
    pub flags: u32,
    pub mask: u64,
}

impl SigAction {
    const fn default() -> Self {
        Self { handler: SIG_DFL, flags: 0, mask: 0 }
    }
}

#[derive(Clone, Copy)]
pub struct Process {
    pub pid: u32,
    pub ppid: u32,
    pub entry: u64,
    pub user_stack: u64,
    pub state: ProcessState,
    pub signals: u64,
    pub sigmask: u64,
    pub sigactions: [SigAction; MAX_SIGNALS as usize],
    pub mmap_regions: [MmapRegion; 16],
    pub mmap_count: u8,
}

impl Process {
    const EMPTY: Self = Self {
        pid: 0,
        ppid: 0,
        entry: 0,
        user_stack: 0,
        state: ProcessState::Empty,
        signals: 0,
        sigmask: 0,
        sigactions: [SigAction::default(); MAX_SIGNALS as usize],
        mmap_regions: [MmapRegion::empty(); 16],
        mmap_count: 0,
    };
}

#[derive(Clone, Copy)]
pub struct MmapRegion {
    pub addr: u64,
    pub len: u64,
    pub prot: u32,
    pub flags: u32,
    pub fd: i32,
    pub offset: u64,
    pub valid: bool,
}

impl MmapRegion {
    const fn empty() -> Self {
        Self { addr: 0, len: 0, prot: 0, flags: 0, fd: -1, offset: 0, valid: false }
    }
}

pub struct ProcessTable {
    processes: [Process; MAX_PROCESSES],
    next_pid: u32,
    cursor: usize,
}

impl<'a> ElfImage<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ElfError> {
        if bytes.len() < ELF_HEADER_SIZE || &bytes[..4] != b"\x7fELF" {
            return Err(ElfError::InvalidHeader);
        }
        if bytes[4] != 2 || bytes[5] != 1 || read_u16(bytes, 18)? != 62 {
            return Err(ElfError::UnsupportedFormat);
        }

        let entry = read_u64(bytes, 24)?;
        let program_offset = usize::try_from(read_u64(bytes, 32)?).map_err(|_| ElfError::InvalidHeader)?;
        let program_entry_size = read_u16(bytes, 54)? as usize;
        let program_count = read_u16(bytes, 56)? as usize;
        if program_entry_size < PROGRAM_HEADER_SIZE || program_count == 0 {
            return Err(ElfError::InvalidHeader);
        }
        let table_size = program_entry_size.checked_mul(program_count).ok_or(ElfError::InvalidHeader)?;
        let table_end = program_offset.checked_add(table_size).ok_or(ElfError::InvalidHeader)?;
        if table_end > bytes.len() {
            return Err(ElfError::InvalidHeader);
        }
        if !(USER_ADDRESS_START..USER_ADDRESS_END).contains(&entry) {
            return Err(ElfError::InvalidAddress);
        }

        let image = Self { bytes, entry, program_offset, program_entry_size, program_count };
        let mut has_load_segment = false;
        let mut entry_is_executable = false;
        for index in 0..program_count {
            if let Some(segment) = image.load_segment(index)? {
                let file_end = segment.offset.checked_add(segment.file_size).ok_or(ElfError::InvalidHeader)?;
                let memory_end = segment.virtual_address.checked_add(segment.memory_size).ok_or(ElfError::InvalidAddress)?;
                if file_end > bytes.len() as u64
                    || segment.file_size > segment.memory_size
                    || segment.memory_size == 0
                    || segment.virtual_address < USER_ADDRESS_START
                    || memory_end > USER_ADDRESS_END
                {
                    return Err(ElfError::InvalidAddress);
                }
                has_load_segment = true;
                if segment.flags & 1 != 0
                    && entry >= segment.virtual_address
                    && entry < memory_end
                {
                    entry_is_executable = true;
                }
            }
        }
        if !has_load_segment {
            return Err(ElfError::NoLoadSegments);
        }
        if !entry_is_executable {
            return Err(ElfError::InvalidAddress);
        }
        Ok(image)
    }

    pub fn entry(&self) -> u64 {
        self.entry
    }

    pub fn load_segment(&self, index: usize) -> Result<Option<LoadSegment>, ElfError> {
        if index >= self.program_count {
            return Ok(None);
        }
        let offset = self.program_offset + index * self.program_entry_size;
        if read_u32(self.bytes, offset)? != 1 {
            return Ok(None);
        }
        Ok(Some(LoadSegment {
            flags: read_u32(self.bytes, offset + 4)?,
            offset: read_u64(self.bytes, offset + 8)?,
            virtual_address: read_u64(self.bytes, offset + 16)?,
            file_size: read_u64(self.bytes, offset + 32)?,
            memory_size: read_u64(self.bytes, offset + 40)?,
        }))
    }
}

pub fn load_elf(
    bytes: &[u8],
    pid: u32,
    frames: &mut FrameAllocator<'_>,
    virtual_memory: &mut VirtualMemory,
) -> Result<Process, ElfError> {
    let image = ElfImage::parse(bytes)?;
    for index in 0..image.program_count {
        let Some(segment) = image.load_segment(index)? else { continue };
        let segment_start = segment.virtual_address & !(PAGE_SIZE - 1);
        let segment_end = align_up(segment.virtual_address.checked_add(segment.memory_size).ok_or(ElfError::InvalidAddress)?)?;
        let mut page = segment_start;
        while page < segment_end {
            let frame = frames.allocate_frame().ok_or(ElfError::OutOfMemory)?;
            unsafe { core::ptr::write_bytes(frame as *mut u8, 0, PAGE_SIZE as usize); }
            if virtual_memory.map_user_frame(page, frame, frames).is_none() {
                let _ = frames.deallocate_frame(frame);
                return Err(ElfError::OutOfMemory);
            }
            page += PAGE_SIZE;
        }
        unsafe {
            core::ptr::copy_nonoverlapping(
                bytes.as_ptr().add(segment.offset as usize),
                segment.virtual_address as *mut u8,
                segment.file_size as usize,
            );
        }
    }

    let stack_start = USER_ADDRESS_END - (USER_STACK_PAGES as u64 * PAGE_SIZE);
    for index in 0..USER_STACK_PAGES {
        let frame = frames.allocate_frame().ok_or(ElfError::OutOfMemory)?;
        unsafe { core::ptr::write_bytes(frame as *mut u8, 0, PAGE_SIZE as usize); }
        if virtual_memory.map_user_frame(stack_start + index as u64 * PAGE_SIZE, frame, frames).is_none() {
            let _ = frames.deallocate_frame(frame);
            return Err(ElfError::OutOfMemory);
        }
    }

    let mut sigactions = [SigAction::default(); MAX_SIGNALS as usize];
    sigactions[SIGCHLD as usize] = SigAction { handler: SIG_IGN, flags: 0, mask: 0 };

    let _ = pid;
    Ok(Process {
        pid,
        ppid: 0,
        entry: image.entry(),
        user_stack: USER_ADDRESS_END - 16,
        state: ProcessState::Ready,
        signals: 0,
        sigmask: 0,
        sigactions,
        mmap_regions: [MmapRegion::empty(); 16],
        mmap_count: 0,
    })
}

fn copy_page_tables(
    src_vmm: &VirtualMemory,
    dst_vmm: &mut VirtualMemory,
    frames: &mut FrameAllocator<'_>,
    start: u64,
    end: u64,
) -> Result<(), ()> {
    let mut addr = start & !(PAGE_SIZE - 1);
    while addr < end {
        let pml4_index = (addr >> 39) & 0x1FF;
        let pdpt_index = (addr >> 30) & 0x1FF;
        let pd_index = (addr >> 21) & 0x1FF;
        let pt_index = (addr >> 12) & 0x1FF;

        let src_pml4 = src_vmm.pml4 as *const u64;
        let dst_pml4 = dst_vmm.pml4 as *mut u64;

        let src_pdpt_entry = unsafe { src_pml4.add(pml4_index as usize).read() };
        if src_pdpt_entry & 1 == 0 {
            addr += 1u64 << 30;
            continue;
        }

        let src_pdpt = (src_pdpt_entry & PAGE_TABLE_ADDRESS_MASK) as *const u64;
        let mut dst_pdpt_entry = unsafe { dst_pml4.add(pml4_index as usize).read() };
        let dst_pdpt = if dst_pdpt_entry & 1 == 0 {
            let frame = frames.allocate_frame().ok_or(())?;
            unsafe { core::ptr::write_bytes(frame as *mut u8, 0, PAGE_SIZE as usize); }
            dst_pdpt_entry = frame | PRESENT_WRITABLE | USER_ACCESSIBLE;
            unsafe { dst_pml4.add(pml4_index as usize).write(dst_pdpt_entry); }
            (dst_pdpt_entry & PAGE_TABLE_ADDRESS_MASK) as *mut u64
        } else {
            (dst_pdpt_entry & PAGE_TABLE_ADDRESS_MASK) as *mut u64
        };

        let src_pd_entry = unsafe { src_pdpt.add(pdpt_index as usize).read() };
        if src_pd_entry & 1 == 0 {
            addr += 1u64 << 21;
            continue;
        }

        let src_pd = (src_pd_entry & PAGE_TABLE_ADDRESS_MASK) as *const u64;
        let mut dst_pd_entry = unsafe { dst_pdpt.add(pdpt_index as usize).read() };
        let dst_pd = if dst_pd_entry & 1 == 0 {
            let frame = frames.allocate_frame().ok_or(())?;
            unsafe { core::ptr::write_bytes(frame as *mut u8, 0, PAGE_SIZE as usize); }
            dst_pd_entry = frame | PRESENT_WRITABLE | USER_ACCESSIBLE;
            unsafe { dst_pdpt.add(pdpt_index as usize).write(dst_pd_entry); }
            (dst_pd_entry & PAGE_TABLE_ADDRESS_MASK) as *mut u64
        } else {
            (dst_pd_entry & PAGE_TABLE_ADDRESS_MASK) as *mut u64
        };

        let src_pt_entry = unsafe { src_pd.add(pd_index as usize).read() };
        if src_pt_entry & 1 == 0 {
            addr += 1u64 << 12;
            continue;
        }

        let src_pt = (src_pt_entry & PAGE_TABLE_ADDRESS_MASK) as *const u64;
        let mut dst_pt_entry = unsafe { dst_pd.add(pd_index as usize).read() };
        let dst_pt = if dst_pt_entry & 1 == 0 {
            let frame = frames.allocate_frame().ok_or(())?;
            unsafe { core::ptr::write_bytes(frame as *mut u8, 0, PAGE_SIZE as usize); }
            dst_pt_entry = frame | PRESENT_WRITABLE | USER_ACCESSIBLE;
            unsafe { dst_pd.add(pd_index as usize).write(dst_pt_entry); }
            (dst_pt_entry & PAGE_TABLE_ADDRESS_MASK) as *mut u64
        } else {
            (dst_pt_entry & PAGE_TABLE_ADDRESS_MASK) as *mut u64
        };

        let src_pte = unsafe { src_pt.add(pt_index as usize).read() };
        if src_pte & 1 != 0 {
            let mut dst_pte = src_pte;
            if dst_pte & USER_ACCESSIBLE != 0 {
                dst_pte &= !0x2;
                dst_pte |= 0x80;
            }
            unsafe { dst_pt.add(pt_index as usize).write(dst_pte); }
        }

        addr += PAGE_SIZE;
    }
    Ok(())
}

impl ProcessTable {
    pub const fn new() -> Self {
        Self { processes: [Process::EMPTY; MAX_PROCESSES], next_pid: 1, cursor: 0 }
    }

    pub fn fork(&mut self, current_pid: u32, frames: &mut FrameAllocator<'_>, vmm: &VirtualMemory) -> Result<u32, ProcessError> {
        let current_idx = self.processes.iter().position(|p| p.pid == current_pid && p.state != ProcessState::Empty)
            .ok_or(ProcessError::InvalidAddress)?;
        let current = self.processes[current_idx];

        let index = self.processes.iter().position(|process| {
            process.state == ProcessState::Empty || process.state == ProcessState::Exited
        }).ok_or(ProcessError::TableFull)?;

        let pid = self.next_pid;
        self.next_pid = self.next_pid.wrapping_add(1).max(1);

        let mut new_vmm = unsafe { VirtualMemory::from_boot_tables() };
        copy_page_tables(vmm, &mut new_vmm, frames, USER_ADDRESS_START, USER_ADDRESS_END).map_err(|_| ProcessError::TableFull)?;

        let mut child = Process {
            pid,
            ppid: current_pid,
            entry: current.entry,
            user_stack: current.user_stack,
            state: ProcessState::Ready,
            signals: 0,
            sigmask: current.sigmask,
            sigactions: current.sigactions,
            mmap_regions: current.mmap_regions,
            mmap_count: current.mmap_count,
        };

        for region in &mut child.mmap_regions[..child.mmap_count as usize] {
            if region.valid && region.flags & MAP_PRIVATE != 0 {
            }
        }

        self.processes[index] = child;
        Ok(pid)
    }

    pub fn exec(&mut self, pid: u32, entry: u64, user_stack: u64, frames: &mut FrameAllocator<'_>, vmm: &mut VirtualMemory) -> Result<(), ProcessError> {
        let process = self.processes.iter_mut().find(|p| p.pid == pid && p.state != ProcessState::Empty)
            .ok_or(ProcessError::InvalidAddress)?;

        for region in &process.mmap_regions[..process.mmap_count as usize] {
            if region.valid {
                let start = region.addr;
                let end = region.addr + region.len;
                let mut addr = start & !(PAGE_SIZE - 1);
                while addr < end {
                    let _ = vmm.unmap_page(addr, frames);
                    addr += PAGE_SIZE;
                }
            }
        }

        process.entry = entry;
        process.user_stack = user_stack;
        process.state = ProcessState::Ready;
        process.signals = 0;
        process.sigmask = 0;
        process.sigactions = [SigAction::default(); MAX_SIGNALS as usize];
        process.sigactions[SIGCHLD as usize] = SigAction { handler: SIG_IGN, flags: 0, mask: 0 };
        process.mmap_regions = [MmapRegion::empty(); 16];
        process.mmap_count = 0;

        Ok(())
    }

    pub fn spawn(&mut self, entry: u64, user_stack: u64) -> Result<u32, ProcessError> {
        if !(USER_ADDRESS_START..USER_ADDRESS_END).contains(&entry)
            || !(USER_ADDRESS_START..=USER_ADDRESS_END).contains(&user_stack)
        {
            return Err(ProcessError::InvalidAddress);
        }
        let index = self.processes.iter().position(|process| {
            process.state == ProcessState::Empty || process.state == ProcessState::Exited
        }).ok_or(ProcessError::TableFull)?;
        let pid = self.next_pid;
        self.next_pid = self.next_pid.wrapping_add(1).max(1);
        self.processes[index] = Process {
            pid,
            ppid: 0,
            entry,
            user_stack,
            state: ProcessState::Ready,
            signals: 0,
            sigmask: 0,
            sigactions: {
                let mut sa = [SigAction::default(); MAX_SIGNALS as usize];
                sa[SIGCHLD as usize] = SigAction { handler: SIG_IGN, flags: 0, mask: 0 };
                sa
            },
            mmap_regions: [MmapRegion::empty(); 16],
            mmap_count: 0,
        };
        Ok(pid)
    }

    pub fn mmap(&mut self, pid: u32, addr: u64, len: u64, prot: u32, flags: u32, fd: i32, offset: u64, frames: &mut FrameAllocator<'_>, vmm: &mut VirtualMemory) -> Result<u64, ProcessError> {
        let process = self.processes.iter_mut().find(|p| p.pid == pid && p.state != ProcessState::Empty)
            .ok_or(ProcessError::InvalidAddress)?;

        let len = (len + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        let addr = if flags & MAP_FIXED != 0 {
            addr
        } else if addr != 0 {
            addr
        } else {
            let mut candidate = USER_ADDRESS_START + 0x100000;
            for region in &process.mmap_regions[..process.mmap_count as usize] {
                if region.valid && candidate + len > region.addr && candidate < region.addr + region.len {
                    candidate = region.addr + region.len;
                    candidate = (candidate + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
                }
            }
            candidate
        };

        if addr + len > USER_ADDRESS_END || addr < USER_ADDRESS_START {
            return Err(ProcessError::InvalidAddress);
        }

        if process.mmap_count >= 16 {
            return Err(ProcessError::TableFull);
        }

        let flags = if flags & MAP_ANONYMOUS != 0 { flags | MAP_PRIVATE } else { flags };

        for page in (0..len).step_by(PAGE_SIZE as usize) {
            let vaddr = addr + page;
            let frame = frames.allocate_frame().ok_or(ProcessError::TableFull)?;
            unsafe { core::ptr::write_bytes(frame as *mut u8, 0, PAGE_SIZE as usize); }
            let mut page_flags = PRESENT_WRITABLE | USER_ACCESSIBLE;
            if prot & PROT_WRITE == 0 {
                page_flags &= !0x2;
                page_flags |= 0x80;
            }
            if vmm.map_user_frame(vaddr, frame, frames).is_none() {
                let _ = frames.deallocate_frame(frame);
                return Err(ProcessError::TableFull);
            }
        }

        process.mmap_regions[process.mmap_count as usize] = MmapRegion {
            addr,
            len,
            prot,
            flags,
            fd,
            offset,
            valid: true,
        };
        process.mmap_count += 1;

        Ok(addr)
    }

    pub fn munmap(&mut self, pid: u32, addr: u64, len: u64, frames: &mut FrameAllocator<'_>, vmm: &mut VirtualMemory) -> Result<(), ProcessError> {
        let process = self.processes.iter_mut().find(|p| p.pid == pid && p.state != ProcessState::Empty)
            .ok_or(ProcessError::InvalidAddress)?;

        let len = (len + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        let end = addr + len;

        for region in &mut process.mmap_regions[..process.mmap_count as usize] {
            if region.valid && addr >= region.addr && end <= region.addr + region.len {
                let mut vaddr = addr;
                while vaddr < end {
                    let _ = vmm.unmap_page(vaddr, frames);
                    vaddr += PAGE_SIZE;
                }
                region.valid = false;
                return Ok(());
            }
        }
        Err(ProcessError::InvalidAddress)
    }

    pub fn sigaction(&mut self, pid: u32, signum: u8, act: &SigAction, oldact: Option<&mut SigAction>) -> Result<(), ProcessError> {
        let process = self.processes.iter_mut().find(|p| p.pid == pid && p.state != ProcessState::Empty)
            .ok_or(ProcessError::InvalidAddress)?;

        if signum == 0 || signum >= MAX_SIGNALS || signum == SIGKILL || signum == SIGSTOP {
            return Err(ProcessError::InvalidAddress);
        }

        if let Some(old) = oldact {
            *old = process.sigactions[signum as usize];
        }
        process.sigactions[signum as usize] = *act;
        Ok(())
    }

    pub fn sigprocmask(&mut self, pid: u32, how: i32, set: Option<u64>, oldset: Option<*mut u64>) -> Result<(), ProcessError> {
        let process = self.processes.iter_mut().find(|p| p.pid == pid && p.state != ProcessState::Empty)
            .ok_or(ProcessError::InvalidAddress)?;

        if let Some(old) = oldset {
            unsafe { *old = process.sigmask; }
        }

        if let Some(set) = set {
            match how {
                0 => process.sigmask |= set,
                1 => process.sigmask &= !set,
                2 => process.sigmask = set,
                _ => return Err(ProcessError::InvalidAddress),
            }
        }
        Ok(())
    }

    pub fn kill(&mut self, pid: u32, signum: u8) -> Result<(), ProcessError> {
        let process = self.processes.iter_mut().find(|p| p.pid == pid && p.state != ProcessState::Empty)
            .ok_or(ProcessError::InvalidAddress)?;

        if signum == 0 || signum >= MAX_SIGNALS {
            return Err(ProcessError::InvalidAddress);
        }

        process.signals |= 1u64 << signum;
        if process.state == ProcessState::Stopped && (signum == SIGCONT || signum == SIGKILL) {
            process.state = ProcessState::Ready;
        }
        Ok(())
    }

    pub fn deliver_signal(&mut self, pid: u32) -> Option<u8> {
        let process = self.processes.iter_mut().find(|p| p.pid == pid && p.state != ProcessState::Empty)?;

        let pending = process.signals & !process.sigmask;
        if pending == 0 {
            return None;
        }

        for sig in 1..MAX_SIGNALS {
            if pending & (1u64 << sig) != 0 {
                let action = process.sigactions[sig as usize];
                process.signals &= !(1u64 << sig);

                if action.handler == SIG_IGN {
                    continue;
                }
                if action.handler == SIG_DFL {
                    match sig {
                        SIGKILL | SIGSTOP => {
                            process.state = ProcessState::Exited;
                            return Some(sig);
                        }
                        SIGCONT => {
                            if process.state == ProcessState::Stopped {
                                process.state = ProcessState::Ready;
                            }
                            continue;
                        }
                        SIGTSTP | SIGTTIN | SIGTTOU => {
                            process.state = ProcessState::Stopped;
                            return Some(sig);
                        }
                        _ => {
                            process.state = ProcessState::Exited;
                            return Some(sig);
                        }
                    }
                }
                return Some(sig);
            }
        }
        None
    }

    pub fn sigreturn(&mut self, pid: u32) -> Result<(), ProcessError> {
        let _process = self.processes.iter_mut().find(|p| p.pid == pid && p.state != ProcessState::Empty)
            .ok_or(ProcessError::InvalidAddress)?;
        Ok(())
    }

    pub fn next_ready(&mut self) -> Option<Process> {
        for step in 0..MAX_PROCESSES {
            let index = (self.cursor + step) % MAX_PROCESSES;
            if self.processes[index].state == ProcessState::Ready {
                self.processes[index].state = ProcessState::Running;
                self.cursor = (index + 1) % MAX_PROCESSES;
                return Some(self.processes[index]);
            }
        }
        None
    }

    pub fn mark_exited(&mut self, pid: u32) -> bool {
        let ppid = self.processes.iter().find(|process| process.pid == pid && process.state != ProcessState::Empty).map(|p| p.ppid);
        
        if let Some(ppid) = ppid {
            if let Some(process) = self.processes.iter_mut().find(|process| process.pid == pid && process.state != ProcessState::Empty) {
                process.state = ProcessState::Exited;
            }
            if let Some(parent) = self.processes.iter_mut().find(|p| p.pid == ppid) {
                parent.signals |= 1u64 << SIGCHLD;
            }
            true
        } else {
            false
        }
    }
}

#[derive(Clone, Copy)]
pub enum ElfError {
    InvalidHeader,
    UnsupportedFormat,
    InvalidAddress,
    NoLoadSegments,
    OutOfMemory,
}

#[derive(Clone, Copy)]
pub enum ProcessError {
    InvalidAddress,
    TableFull,
}

#[no_mangle]
pub extern "C" fn kernel_syscall_dispatch(registers: *mut SyscallRegisters) {
    let registers = unsafe { &mut *registers };
    match registers.rax {
        1 => {
            let address = registers.rdi;
            let length = registers.rsi.min(1024) as usize;
            let virtual_memory = unsafe { VirtualMemory::from_boot_tables() };
            if virtual_memory.is_user_range_mapped(address, length) {
                let bytes = unsafe { core::slice::from_raw_parts(address as *const u8, length) };
                crate::kernel::serial::write(bytes);
                registers.rax = length as u64;
            } else {
                registers.rax = u64::MAX;
            }
        }
        2 => {
            let pid = registers.rdi as u32;
            let addr = registers.rsi;
            let len = registers.rdx;
            let prot = registers.r10 as u32;
            let flags = registers.r8 as u32;
            let fd = registers.r9 as i32;
            let offset = registers.r10;
            let frames = &mut FrameAllocator::new(
                unsafe { core::mem::zeroed() },
                unsafe { core::mem::zeroed() },
                unsafe { core::mem::zeroed() },
                None,
            );
            let mut vmm = unsafe { VirtualMemory::from_boot_tables() };
            let process_table = unsafe { &mut *(0xFFFF_8000_0000_1000 as *mut ProcessTable) };
            match process_table.mmap(pid, addr, len, prot, flags, fd, offset, frames, &mut vmm) {
                Ok(result) => registers.rax = result,
                Err(_) => registers.rax = MAP_FAILED,
            }
        }
        3 => {
            let pid = registers.rdi as u32;
            let addr = registers.rsi;
            let len = registers.rdx;
            let frames = &mut FrameAllocator::new(
                unsafe { core::mem::zeroed() },
                unsafe { core::mem::zeroed() },
                unsafe { core::mem::zeroed() },
                None,
            );
            let mut vmm = unsafe { VirtualMemory::from_boot_tables() };
            let process_table = unsafe { &mut *(0xFFFF_8000_0000_1000 as *mut ProcessTable) };
            match process_table.munmap(pid, addr, len, frames, &mut vmm) {
                Ok(_) => registers.rax = 0,
                Err(_) => registers.rax = u64::MAX,
            }
        }
        4 => {
            let pid = registers.rdi as u32;
            let signum = registers.rsi as u8;
            let act_ptr = registers.rdx as *const SigAction;
            let oldact_ptr = registers.r10 as *mut SigAction;
            let process_table = unsafe { &mut *(0xFFFF_8000_0000_1000 as *mut ProcessTable) };
            let act = if act_ptr.is_null() { None } else { Some(unsafe { &*act_ptr }) };
            let oldact = if oldact_ptr.is_null() { None } else { Some(unsafe { &mut *oldact_ptr }) };
            if let Some(act) = act {
                match process_table.sigaction(pid, signum, act, oldact) {
                    Ok(_) => registers.rax = 0,
                    Err(_) => registers.rax = u64::MAX,
                }
            } else {
                registers.rax = u64::MAX;
            }
        }
        5 => {
            let pid = registers.rdi as u32;
            let how = registers.rsi as i32;
            let set = if registers.rdx != 0 { Some(registers.rdx) } else { None };
            let oldset = if registers.r10 != 0 { Some(registers.r10 as *mut u64) } else { None };
            let process_table = unsafe { &mut *(0xFFFF_8000_0000_1000 as *mut ProcessTable) };
            match process_table.sigprocmask(pid, how, set, oldset) {
                Ok(_) => registers.rax = 0,
                Err(_) => registers.rax = u64::MAX,
            }
        }
        6 => {
            let pid = registers.rdi as u32;
            let signum = registers.rsi as u8;
            let process_table = unsafe { &mut *(0xFFFF_8000_0000_1000 as *mut ProcessTable) };
            match process_table.kill(pid, signum) {
                Ok(_) => registers.rax = 0,
                Err(_) => registers.rax = u64::MAX,
            }
        }
        7 => {
            let pid = registers.rdi as u32;
            let process_table = unsafe { &mut *(0xFFFF_8000_0000_1000 as *mut ProcessTable) };
            match process_table.sigreturn(pid) {
                Ok(_) => registers.rax = 0,
                Err(_) => registers.rax = u64::MAX,
            }
        }
        8 => {
            let pid = registers.rdi as u32;
            let frames = &mut FrameAllocator::new(
                unsafe { core::mem::zeroed() },
                unsafe { core::mem::zeroed() },
                unsafe { core::mem::zeroed() },
                None,
            );
            let vmm = unsafe { VirtualMemory::from_boot_tables() };
            let process_table = unsafe { &mut *(0xFFFF_8000_0000_1000 as *mut ProcessTable) };
            match process_table.fork(pid, frames, &vmm) {
                Ok(child_pid) => registers.rax = child_pid as u64,
                Err(_) => registers.rax = u64::MAX,
            }
        }
        9 => {
            let pid = registers.rdi as u32;
            let entry = registers.rsi;
            let stack = registers.rdx;
            let frames = &mut FrameAllocator::new(
                unsafe { core::mem::zeroed() },
                unsafe { core::mem::zeroed() },
                unsafe { core::mem::zeroed() },
                None,
            );
            let mut vmm = unsafe { VirtualMemory::from_boot_tables() };
            let process_table = unsafe { &mut *(0xFFFF_8000_0000_1000 as *mut ProcessTable) };
            match process_table.exec(pid, entry, stack, frames, &mut vmm) {
                Ok(_) => registers.rax = 0,
                Err(_) => registers.rax = u64::MAX,
            }
        }
        0 => registers.rax = 0,
        _ => registers.rax = u64::MAX,
    }
}

#[repr(C)]
pub struct SyscallRegisters {
    r15: u64,
    r14: u64,
    r13: u64,
    r12: u64,
    r11: u64,
    r10: u64,
    r9: u64,
    r8: u64,
    rdi: u64,
    rsi: u64,
    rbp: u64,
    rdx: u64,
    rcx: u64,
    rbx: u64,
    rax: u64,
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, ElfError> {
    let slice = bytes.get(offset..offset.checked_add(2).ok_or(ElfError::InvalidHeader)?).ok_or(ElfError::InvalidHeader)?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, ElfError> {
    let slice = bytes.get(offset..offset.checked_add(4).ok_or(ElfError::InvalidHeader)?).ok_or(ElfError::InvalidHeader)?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, ElfError> {
    let slice = bytes.get(offset..offset.checked_add(8).ok_or(ElfError::InvalidHeader)?).ok_or(ElfError::InvalidHeader)?;
    Ok(u64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

#[allow(dead_code)]
extern "C" {
    fn enter_user_mode(entry: u64, stack: u64) -> !;
}

#[allow(dead_code)]
pub unsafe fn enter(process: Process) -> ! {
    enter_user_mode(process.entry, process.user_stack)
}

fn align_up(value: u64) -> Result<u64, ElfError> {
    value.checked_add(PAGE_SIZE - 1).map(|aligned| aligned & !(PAGE_SIZE - 1)).ok_or(ElfError::InvalidAddress)
}