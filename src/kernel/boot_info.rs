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

use core::mem::size_of;
use core::ptr;
use core::slice;

const TAG_END: u32 = 0;
const TAG_MEMORY_MAP: u32 = 6;
const TAG_FRAMEBUFFER: u32 = 8;
const MAX_BOOT_INFO_SIZE: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy)]
pub struct MemoryRegion {
    pub base: u64,
    pub length: u64,
    pub kind: u32,
}

#[derive(Clone, Copy)]
pub struct ColorField {
    pub shift: u8,
    pub width: u8,
}

#[derive(Clone, Copy)]
pub struct FramebufferInfo {
    pub address: u64,
    pub pitch: u32,
    pub width: u32,
    pub height: u32,
    pub bits_per_pixel: u8,
    pub red: ColorField,
    pub green: ColorField,
    pub blue: ColorField,
}

#[derive(Clone, Copy)]
pub struct MemoryMap<'a> {
    entries: &'a [u8],
    entry_size: usize,
}

pub struct MemoryMapIter<'a> {
    entries: &'a [u8],
    entry_size: usize,
    offset: usize,
}

pub struct BootInfo<'a> {
    raw: &'a [u8],
    memory_map: MemoryMap<'a>,
    framebuffer: Option<FramebufferInfo>,
}

#[derive(Clone, Copy, Debug)]
pub enum BootInfoError {
    NullPointer,
    InvalidSize,
    MalformedTag,
    MissingEndTag,
    MissingMemoryMap,
    InvalidMemoryMap,
}

impl<'a> BootInfo<'a> {
    /// `info` must point to a readable Multiboot2 information structure supplied by the bootloader.
    pub unsafe fn parse(info: *const u8) -> Result<Self, BootInfoError> {
        if info.is_null() {
            return Err(BootInfoError::NullPointer);
        }

        let total_size = ptr::read_unaligned(info.cast::<u32>()) as usize;
        if !(16..=MAX_BOOT_INFO_SIZE).contains(&total_size) {
            return Err(BootInfoError::InvalidSize);
        }

        let raw = slice::from_raw_parts(info, total_size);
        let mut offset = 8usize;
        let mut memory_map = None;
        let mut framebuffer = None;
        let mut found_end = false;

        while offset < raw.len() {
            let header_end = offset.checked_add(8).ok_or(BootInfoError::MalformedTag)?;
            if header_end > raw.len() {
                return Err(BootInfoError::MalformedTag);
            }

            let tag_type = read_u32(raw, offset).ok_or(BootInfoError::MalformedTag)?;
            let tag_size = read_u32(raw, offset + 4).ok_or(BootInfoError::MalformedTag)? as usize;
            let tag_end = offset.checked_add(tag_size).ok_or(BootInfoError::MalformedTag)?;
            if tag_size < 8 || tag_end > raw.len() {
                return Err(BootInfoError::MalformedTag);
            }

            let tag = &raw[offset..tag_end];
            match tag_type {
                TAG_END => {
                    if tag_size != 8 {
                        return Err(BootInfoError::MalformedTag);
                    }
                    found_end = true;
                    break;
                }
                TAG_MEMORY_MAP => memory_map = Some(parse_memory_map(tag)?),
                TAG_FRAMEBUFFER => framebuffer = parse_framebuffer(tag)?,
                _ => {}
            }

            offset = tag_end.checked_add(7).ok_or(BootInfoError::MalformedTag)? & !7;
        }

        if !found_end {
            return Err(BootInfoError::MissingEndTag);
        }

        let memory_map = memory_map.ok_or(BootInfoError::MissingMemoryMap)?;
        if memory_map.iter().next().is_none() {
            return Err(BootInfoError::InvalidMemoryMap);
        }

        Ok(Self { raw, memory_map, framebuffer })
    }

    pub fn memory_map(&self) -> MemoryMap<'a> {
        self.memory_map
    }

    pub fn framebuffer(&self) -> Option<FramebufferInfo> {
        self.framebuffer
    }

    pub fn reserved_region(&self) -> MemoryRegion {
        MemoryRegion {
            base: self.raw.as_ptr() as u64,
            length: self.raw.len() as u64,
            kind: 0,
        }
    }
}

impl MemoryMap<'_> {
    pub fn iter(&self) -> MemoryMapIter<'_> {
        MemoryMapIter { entries: self.entries, entry_size: self.entry_size, offset: 0 }
    }
}

impl Iterator for MemoryMapIter<'_> {
    type Item = MemoryRegion;

    fn next(&mut self) -> Option<Self::Item> {
        if self.offset.checked_add(self.entry_size)? > self.entries.len() {
            return None;
        }

        let entry = unsafe { self.entries.as_ptr().add(self.offset) };
        self.offset += self.entry_size;
        Some(unsafe {
            MemoryRegion {
                base: ptr::read_unaligned(entry.cast::<u64>()),
                length: ptr::read_unaligned(entry.add(size_of::<u64>()).cast::<u64>()),
                kind: ptr::read_unaligned(entry.add(2 * size_of::<u64>()).cast::<u32>()),
            }
        })
    }
}

fn parse_memory_map(tag: &[u8]) -> Result<MemoryMap<'_>, BootInfoError> {
    if tag.len() < 16 {
        return Err(BootInfoError::InvalidMemoryMap);
    }

    let entry_size = read_u32(tag, 8).ok_or(BootInfoError::InvalidMemoryMap)? as usize;
    let entries = &tag[16..];
    if entry_size < 24 || entries.is_empty() || entries.len() % entry_size != 0 {
        return Err(BootInfoError::InvalidMemoryMap);
    }

    Ok(MemoryMap { entries, entry_size })
}

fn parse_framebuffer(tag: &[u8]) -> Result<Option<FramebufferInfo>, BootInfoError> {
    if tag.len() < 32 {
        return Err(BootInfoError::MalformedTag);
    }

    if tag[29] != 1 || tag.len() < 38 {
        return Ok(None);
    }

    let bits_per_pixel = tag[28];
    if bits_per_pixel != 24 && bits_per_pixel != 32 {
        return Ok(None);
    }

    let width = read_u32(tag, 20).ok_or(BootInfoError::MalformedTag)?;
    let height = read_u32(tag, 24).ok_or(BootInfoError::MalformedTag)?;
    let pitch = read_u32(tag, 16).ok_or(BootInfoError::MalformedTag)?;
    let address = read_u64(tag, 8).ok_or(BootInfoError::MalformedTag)?;
    let minimum_pitch = (width as u64)
        .checked_mul((bits_per_pixel / 8) as u64)
        .ok_or(BootInfoError::MalformedTag)?;
    if width == 0 || height == 0 || (pitch as u64) < minimum_pitch {
        return Err(BootInfoError::MalformedTag);
    }
    address.checked_add((pitch as u64).checked_mul(height as u64).ok_or(BootInfoError::MalformedTag)?)
        .ok_or(BootInfoError::MalformedTag)?;

    let color_field = |offset| ColorField { shift: tag[offset], width: tag[offset + 1] };
    let red = color_field(32);
    let green = color_field(34);
    let blue = color_field(36);
    if !valid_color_field(red, bits_per_pixel)
        || !valid_color_field(green, bits_per_pixel)
        || !valid_color_field(blue, bits_per_pixel)
    {
        return Ok(None);
    }

    Ok(Some(FramebufferInfo {
        address,
        pitch,
        width,
        height,
        bits_per_pixel,
        red,
        green,
        blue,
    }))
}

fn valid_color_field(field: ColorField, bits_per_pixel: u8) -> bool {
    field.width > 0 && field.shift.saturating_add(field.width) <= bits_per_pixel
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let value = bytes.get(offset..offset.checked_add(size_of::<u32>())?)?;
    Some(unsafe { ptr::read_unaligned(value.as_ptr().cast()) })
}

fn read_u64(bytes: &[u8], offset: usize) -> Option<u64> {
    let value = bytes.get(offset..offset.checked_add(size_of::<u64>())?)?;
    Some(unsafe { ptr::read_unaligned(value.as_ptr().cast()) })
}
