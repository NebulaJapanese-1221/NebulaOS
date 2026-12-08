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

use super::boot_info::{MemoryMap, MemoryRegion};

const RSDP_SIGNATURE: u64 = 0x2052_5450_2044_5352;
const XSDT_SIGNATURE: u32 = 0x5444_5358;
const FADT_SIGNATURE: u32 = 0x5043_4146;
const MADT_SIGNATURE: u32 = 0x4349_5041;
const HPET_SIGNATURE: u32 = 0x5445_5048;

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct Rsdp {
    signature: u64,
    checksum: u8,
    oem_id: [u8; 6],
    revision: u8,
    rsdt_address: u32,
    length: u32,
    xsdt_address: u64,
    extended_checksum: u8,
    reserved: [u8; 3],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct SdtHeader {
    signature: u32,
    length: u32,
    revision: u8,
    checksum: u8,
    oem_id: [u8; 6],
    oem_table_id: [u8; 8],
    oem_revision: u32,
    creator_id: u32,
    creator_revision: u32,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct Fadt {
    header: SdtHeader,
    firmware_ctrl: u32,
    dsdt: u32,
    reserved0: u8,
    preferred_pm_profile: u8,
    sci_int: u16,
    smi_cmd: u32,
    acpi_enable: u8,
    acpi_disable: u8,
    s4bios_req: u8,
    pstate_cnt: u8,
    pm1a_evt_blk: u32,
    pm1b_evt_blk: u32,
    pm1a_cnt_blk: u32,
    pm1b_cnt_blk: u32,
    pm2_cnt_blk: u32,
    pm_tmr_blk: u32,
    gpe0_blk: u32,
    gpe1_blk: u32,
    pm1_evt_len: u8,
    pm1_cnt_len: u8,
    pm2_cnt_len: u8,
    pm_tmr_len: u8,
    gpe0_blk_len: u8,
    gpe1_blk_len: u8,
    gpe1_base: u8,
    cst_cnt: u16,
    p_lvl2_lat: u16,
    p_lvl3_lat: u16,
    flush_size: u16,
    flush_stride: u16,
    duty_offset: u8,
    duty_width: u8,
    day_alrm: u8,
    mon_alrm: u8,
    century: u8,
    iapc_boot_arch: u16,
    reserved1: u8,
    flags: u32,
    reset_reg: [u8; 12],
    reset_value: u8,
    reserved2: [u8; 3],
    x_firmware_ctrl: u64,
    x_dsdt: u64,
    x_pm1a_evt_blk: [u8; 12],
    x_pm1b_evt_blk: [u8; 12],
    x_pm1a_cnt_blk: [u8; 12],
    x_pm1b_cnt_blk: [u8; 12],
    x_pm2_cnt_blk: [u8; 12],
    x_pm_tmr_blk: [u8; 12],
    x_gpe0_blk: [u8; 12],
    x_gpe1_blk: [u8; 12],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct Madt {
    header: SdtHeader,
    local_apic_address: u32,
    flags: u32,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct MadtEntryHeader {
    entry_type: u8,
    length: u8,
}

const MADT_LAPIC: u8 = 0;
const MADT_IOAPIC: u8 = 1;
const MADT_INTERRUPT_OVERRIDE: u8 = 2;
const MADT_NMI: u8 = 3;
const MADT_LAPIC_OVERRIDE: u8 = 5;
const MADT_IO_SAPIC: u8 = 6;
const MADT_LOCAL_SAPIC: u8 = 7;
const MADT_X2APIC: u8 = 9;

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct MadtLocalApic {
    header: MadtEntryHeader,
    processor_id: u8,
    apic_id: u8,
    flags: u32,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct MadtIoApic {
    header: MadtEntryHeader,
    io_apic_id: u8,
    reserved: u8,
    io_apic_address: u32,
    global_system_interrupt_base: u32,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct MadtInterruptOverride {
    header: MadtEntryHeader,
    bus: u8,
    source: u8,
    global_system_interrupt: u32,
    flags: u16,
}

pub struct AcpiTables {
    pub rsdp: Rsdp,
    pub fadt: Option<Fadt>,
    pub madt: Option<Madt>,
    pub local_apics: heapless::Vec<MadtLocalApic, 32>,
    pub io_apics: heapless::Vec<MadtIoApic, 8>,
    pub interrupt_overrides: heapless::Vec<MadtInterruptOverride, 16>,
}

impl AcpiTables {
    pub fn parse(memory_map: &MemoryMap<'_>, reserved_region: MemoryRegion) -> Result<Self, AcpiError> {
        let rsdp = find_rsdp(memory_map, reserved_region)?;
        let xsdt_addr = if rsdp.revision >= 2 { rsdp.xsdt_address } else { rsdp.rsdt_address as u64 };
        let xsdt = unsafe { &*(xsdt_addr as *const SdtHeader) };
        let xsdt = validate_table(xsdt, XSDT_SIGNATURE)?;

        let mut tables = Self {
            rsdp,
            fadt: None,
            madt: None,
            local_apics: heapless::Vec::new(),
            io_apics: heapless::Vec::new(),
            interrupt_overrides: heapless::Vec::new(),
        };

        let entry_count = ((xsdt.length as usize) - size_of::<SdtHeader>()) / 8;
        let entries = unsafe { slice::from_raw_parts((xsdt as *const SdtHeader).add(1).cast::<u64>(), entry_count) };

        for &entry_addr in entries {
            let table = unsafe { &*(entry_addr as *const SdtHeader) };
            let table = validate_table(table, table.signature)?;

            match table.signature {
                FADT_SIGNATURE => {
                    tables.fadt = Some(unsafe { ptr::read(table as *const SdtHeader as *const Fadt) });
                }
                MADT_SIGNATURE => {
                    let madt = unsafe { ptr::read(table as *const SdtHeader as *const Madt) };
                    tables.madt = Some(madt);
                    parse_madt_entries(&mut tables, table);
                }
                _ => {}
            }
        }

        Ok(tables)
    }
}

fn find_rsdp(memory_map: &MemoryMap<'_>, reserved_region: MemoryRegion) -> Result<Rsdp, AcpiError> {
    for region in memory_map.iter() {
        if region.kind != 1 {
            continue;
        }
        let region_start = region.base;
        let region_end = region.base.saturating_add(region.length);
        if region_start >= 0xE0000 && region_end <= 0x100000 {
            let rsdp = scan_rsdp_range(region_start, region_end)?;
            if let Some(rsdp) = rsdp {
                return Ok(rsdp);
            }
        }
    }

    if reserved_region.length > 0 {
        let rsdp = scan_rsdp_range(reserved_region.base, reserved_region.base.saturating_add(reserved_region.length))?;
        if let Some(rsdp) = rsdp {
            return Ok(rsdp);
        }
    }

    Err(AcpiError::RsdpNotFound)
}

fn scan_rsdp_range(start: u64, end: u64) -> Result<Option<Rsdp>, AcpiError> {
    let mut addr = (start + 15) & !15;
    while addr + size_of::<Rsdp>() as u64 <= end {
        let rsdp = unsafe { &*(addr as *const Rsdp) };
        if rsdp.signature == RSDP_SIGNATURE {
            if checksum(rsdp as *const Rsdp as *const u8, if rsdp.revision >= 2 { size_of::<Rsdp>() } else { 20 }) == 0 {
                return Ok(Some(*rsdp));
            }
        }
        addr += 16;
    }
    Ok(None)
}

fn validate_table<'a>(table: &'a SdtHeader, expected_sig: u32) -> Result<&'a SdtHeader, AcpiError> {
    if table.signature != expected_sig {
        return Err(AcpiError::InvalidSignature);
    }
    if table.length < size_of::<SdtHeader>() as u32 {
        return Err(AcpiError::InvalidLength);
    }
    if checksum(table as *const SdtHeader as *const u8, table.length as usize) != 0 {
        return Err(AcpiError::ChecksumFailed);
    }
    Ok(table)
}

fn checksum(ptr: *const u8, len: usize) -> u8 {
    let slice = unsafe { slice::from_raw_parts(ptr, len) };
    let mut sum = 0u8;
    for &byte in slice {
        sum = sum.wrapping_add(byte);
    }
    sum
}

fn parse_madt_entries(tables: &mut AcpiTables, madt: &SdtHeader) {
    let data = unsafe { slice::from_raw_parts((madt as *const SdtHeader).add(1) as *const u8, madt.length as usize - size_of::<SdtHeader>()) };
    let mut offset = 0;
    while offset < data.len() {
        if offset + 2 > data.len() {
            break;
        }
        let header = unsafe { &*(data.as_ptr().add(offset) as *const MadtEntryHeader) };
        if header.length < 2 || offset + header.length as usize > data.len() {
            break;
        }
        match header.entry_type {
            MADT_LAPIC => {
                let entry = unsafe { ptr::read(data.as_ptr().add(offset) as *const MadtLocalApic) };
                let _ = tables.local_apics.push(entry);
            }
            MADT_IOAPIC => {
                let entry = unsafe { ptr::read(data.as_ptr().add(offset) as *const MadtIoApic) };
                let _ = tables.io_apics.push(entry);
            }
            MADT_INTERRUPT_OVERRIDE => {
                let entry = unsafe { ptr::read(data.as_ptr().add(offset) as *const MadtInterruptOverride) };
                let _ = tables.interrupt_overrides.push(entry);
            }
            _ => {}
        }
        offset += header.length as usize;
    }
}

#[derive(Clone, Copy, Debug)]
pub enum AcpiError {
    RsdpNotFound,
    InvalidSignature,
    InvalidLength,
    ChecksumFailed,
}

pub fn pm1a_control_block(fadt: &Fadt) -> u32 {
    if fadt.header.revision >= 3 && fadt.x_pm1a_cnt_blk[0] != 0 {
        u64::from_le_bytes(fadt.x_pm1a_cnt_blk[..8].try_into().unwrap()) as u32
    } else {
        fadt.pm1a_cnt_blk
    }
}

pub fn pm_timer_block(fadt: &Fadt) -> u32 {
    if fadt.header.revision >= 3 && fadt.x_pm_tmr_blk[0] != 0 {
        u64::from_le_bytes(fadt.x_pm_tmr_blk[..8].try_into().unwrap()) as u32
    } else {
        fadt.pm_tmr_blk
    }
}

pub fn shutdown(fadt: &Fadt) {
    let pm1a = pm1a_control_block(fadt);
    if pm1a != 0 {
        unsafe {
            core::arch::asm!(
                "out dx, eax",
                in("dx") pm1a,
                in("eax") 0x2000u32,
            );
        }
    }
}