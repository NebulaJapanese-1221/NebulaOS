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
use crate::kernel::memory::virtual_memory::VirtualMemory;

pub const USER_ADDRESS_START: u64 = 0x0000_4000_0000_0000;
pub const USER_ADDRESS_END: u64 = USER_ADDRESS_START + 0x4000_0000;
const ELF_HEADER_SIZE: usize = 64;
const PROGRAM_HEADER_SIZE: usize = 56;
const MAX_PROCESSES: usize = 16;
const PAGE_SIZE: u64 = 4096;
const USER_STACK_PAGES: usize = 4;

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
}

#[derive(Clone, Copy)]
pub struct Process {
    pub pid: u32,
    pub entry: u64,
    pub user_stack: u64,
    pub state: ProcessState,
}

impl Process {
    const EMPTY: Self = Self { pid: 0, entry: 0, user_stack: 0, state: ProcessState::Empty };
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

    let _ = pid;
    Ok(Process {
        pid,
        entry: image.entry(),
        user_stack: USER_ADDRESS_END - 16,
        state: ProcessState::Ready,
    })
}

impl ProcessTable {
    pub const fn new() -> Self {
        Self { processes: [Process::EMPTY; MAX_PROCESSES], next_pid: 1, cursor: 0 }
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
        self.processes[index] = Process { pid, entry, user_stack, state: ProcessState::Ready };
        Ok(pid)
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
        if let Some(process) = self.processes.iter_mut().find(|process| process.pid == pid && process.state != ProcessState::Empty) {
            process.state = ProcessState::Exited;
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
