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

use super::super::boot_info::{FramebufferInfo, MemoryMap, MemoryRegion};

const PAGE_SIZE: u64 = 4096;
const LOW_MEMORY_END: u64 = 0x10_0000;
const IDENTITY_MAP_END: u64 = 1u64 << 32;

pub struct FrameAllocator<'a> {
    memory_map: MemoryMap<'a>,
    reserved: [MemoryRegion; 3],
    cursor: u64,
    free_head: u64,
}

impl<'a> FrameAllocator<'a> {
    pub fn new(
        memory_map: MemoryMap<'a>,
        kernel: MemoryRegion,
        boot_info: MemoryRegion,
        framebuffer: Option<FramebufferInfo>,
    ) -> Self {
        let framebuffer_region = framebuffer.map_or(
            MemoryRegion { base: 0, length: 0, kind: 0 },
            |info| MemoryRegion {
                base: info.address,
                length: info.pitch as u64 * info.height as u64,
                kind: 0,
            },
        );

        Self {
            memory_map,
            reserved: [kernel, boot_info, framebuffer_region],
            cursor: LOW_MEMORY_END,
            free_head: 0,
        }
    }

    pub fn allocate_frame(&mut self) -> Option<u64> {
        if self.free_head != 0 {
            let frame = self.free_head;
            self.free_head = unsafe { (frame as *const u64).read_volatile() };
            return Some(frame);
        }

        for region in self.memory_map.iter() {
            if region.kind != 1 || region.length == 0 {
                continue;
            }

            let region_end = region.base.checked_add(region.length)?.min(IDENTITY_MAP_END);
            let mut candidate = align_up(region.base.max(self.cursor).max(LOW_MEMORY_END))?;

            loop {
                let candidate_end = candidate.checked_add(PAGE_SIZE)?;
                if candidate_end > region_end {
                    break;
                }

                let mut skip_to = candidate;
                for reserved in self.reserved {
                    if reserved.length == 0 {
                        continue;
                    }
                    let reserved_end = reserved.base.checked_add(reserved.length)?;
                    if candidate < reserved_end && reserved.base < candidate_end {
                        skip_to = skip_to.max(reserved_end);
                    }
                }

                if skip_to != candidate {
                    candidate = align_up(skip_to)?;
                    continue;
                }

                self.cursor = candidate_end;
                return Some(candidate);
            }
        }

        self.cursor = IDENTITY_MAP_END;
        None
    }

    pub fn deallocate_frame(&mut self, frame: u64) -> Result<(), ()> {
        if frame < LOW_MEMORY_END || frame >= IDENTITY_MAP_END || frame % PAGE_SIZE != 0 {
            return Err(());
        }
        let is_usable_ram = self.memory_map.iter().any(|region| {
            region.kind == 1
                && frame >= region.base
                && frame.checked_add(PAGE_SIZE).is_some_and(|end| end <= region.base.saturating_add(region.length))
        });
        if !is_usable_ram {
            return Err(());
        }
        if self.reserved.iter().any(|region| {
            region.length != 0
                && frame < region.base.saturating_add(region.length)
                && region.base < frame.saturating_add(PAGE_SIZE)
        }) {
            return Err(());
        }

        let mut current = self.free_head;
        while current != 0 {
            if current == frame {
                return Err(());
            }
            current = unsafe { (current as *const u64).read_volatile() };
        }

        unsafe { (frame as *mut u64).write_volatile(self.free_head); }
        self.free_head = frame;
        Ok(())
    }
}

fn align_up(value: u64) -> Option<u64> {
    value.checked_add(PAGE_SIZE - 1).map(|aligned| aligned & !(PAGE_SIZE - 1))
}
