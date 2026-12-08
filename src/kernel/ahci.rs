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
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use super::pci::{self, PciDevice};
use super::memory::frame_allocator::FrameAllocator;
use super::memory::virtual_memory::{VirtualMemory, PRESENT_WRITABLE};

const HBA_CAP: usize = 0x00;
const HBA_GHC: usize = 0x04;
const HBA_IS: usize = 0x08;
const HBA_PI: usize = 0x0C;
const HBA_VS: usize = 0x10;
const HBA_CCC_CTL: usize = 0x14;
const HBA_CCC_PORTS: usize = 0x18;
const HBA_CAP2: usize = 0x24;
const HBA_BOHC: usize = 0x28;

const PORT_CLB: usize = 0x00;
const PORT_CLBU: usize = 0x04;
const PORT_FB: usize = 0x08;
const PORT_FBU: usize = 0x0C;
const PORT_IS: usize = 0x10;
const PORT_IE: usize = 0x14;
const PORT_CMD: usize = 0x18;
const PORT_TFD: usize = 0x20;
const PORT_SIG: usize = 0x24;
const PORT_SSTS: usize = 0x28;
const PORT_SCTL: usize = 0x2C;
const PORT_SERR: usize = 0x30;
const PORT_SACT: usize = 0x34;
const PORT_CI: usize = 0x38;
const PORT_SNTF: usize = 0x3C;
const PORT_FBS: usize = 0x40;
const PORT_DEVSLP: usize = 0x44;

const CMD_ST: u32 = 1 << 0;
const CMD_FRE: u32 = 1 << 4;
const CMD_CLO: u32 = 1 << 3;
const CMD_POD: u32 = 1 << 13;
const CMD_ICC_ACTIVE: u32 = 1 << 28;
const CMD_ASP: u32 = 1 << 27;
const CMD_ALPE: u32 = 1 << 26;
const CMD_DLAE: u32 = 1 << 25;
const CMD_ATAPI: u32 = 1 << 24;
const HBA_GHC_AE: u32 = 1 << 31;
const HBA_GHC_IE: u32 = 1 << 1;
const HBA_GHC_HR: u32 = 1 << 0;

const SSTS_DET_PRESENT: u32 = 0x3;
const SSTS_IPM_ACTIVE: u32 = 0x1 << 8;

const SIG_ATA: u32 = 0x00000101;
const SIG_ATAPI: u32 = 0xEB140101;
const SIG_SEMB: u32 = 0xC33C0101;
const SIG_PM: u32 = 0x96690101;

const FIS_TYPE_REG_H2D: u8 = 0x27;
const FIS_TYPE_REG_D2H: u8 = 0x34;
const FIS_TYPE_DMA_SETUP: u8 = 0x41;
const FIS_TYPE_PIO_SETUP: u8 = 0x5F;
const FIS_TYPE_DMA_ACTIVATE: u8 = 0x39;

const CMD_READ_DMA_EXT: u8 = 0x25;
const CMD_WRITE_DMA_EXT: u8 = 0x35;
const CMD_IDENTIFY: u8 = 0xEC;
const CMD_FLUSH_CACHE: u8 = 0xE7;

const MAX_PORTS: usize = 32;
const CMD_SLOTS: usize = 32;
const CMD_TABLE_SIZE: usize = 0x80;
const FIS_SIZE: usize = 256;
const CMD_LIST_SIZE: usize = CMD_SLOTS * 32;
const RX_FIS_SIZE: usize = FIS_SIZE;
const RX_FIS_OFFSET: usize = 0;
const CMD_LIST_OFFSET: usize = RX_FIS_OFFSET + RX_FIS_SIZE;
const CMD_TABLE_OFFSET: usize = CMD_LIST_OFFSET + CMD_LIST_SIZE;
const PORT_MEM_SIZE: usize = CMD_TABLE_OFFSET + CMD_SLOTS * CMD_TABLE_SIZE;

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct HbaPort {
    clb: u32,
    clbu: u32,
    fb: u32,
    fbu: u32,
    is_: u32,
    ie: u32,
    cmd: u32,
    rsv0: u32,
    tfd: u32,
    sig: u32,
    ssts: u32,
    sctl: u32,
    serr: u32,
    sact: u32,
    ci: u32,
    sntf: u32,
    fbs: u32,
    devslp: u32,
    rsv1: [u32; 10],
    vs: [u32; 4],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct HbaMem {
    cap: u32,
    ghc: u32,
    is_: u32,
    pi: u32,
    vs: u32,
    ccc_ctl: u32,
    ccc_ports: u32,
    rsv0: [u32; 5],
    cap2: u32,
    bohc: u32,
    rsv1: [u32; 16],
    ports: [HbaPort; MAX_PORTS],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct HbaCmdHeader {
    cfl: u8,
    a: u8,
    w: u8,
    p: u8,
    r: u16,
    prdtl: u16,
    prdbc: u32,
    ctba: u32,
    ctbau: u32,
    rsv: [u32; 4],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct HbaPrdtEntry {
    dba: u32,
    dbau: u32,
    rsv0: u32,
    dbc: u32,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct HbaCmdTable {
    cfis: [u8; 64],
    acmd: [u8; 16],
    rsv: [u8; 48],
    prdt: [HbaPrdtEntry; 1],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct FisRegH2D {
    fis_type: u8,
    pmport_c: u8,
    command: u8,
    featurel: u8,
    lba0: u8,
    lba1: u8,
    lba2: u8,
    device: u8,
    lba3: u8,
    lba4: u8,
    lba5: u8,
    featureh: u8,
    countl: u8,
    counth: u8,
    icc: u8,
    control: u8,
    rsv: [u8; 4],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct IdentifyData {
    general_config: u16,
    num_cylinders: u16,
    reserved1: u16,
    num_heads: u16,
    bytes_per_track: u16,
    bytes_per_sector: u16,
    sectors_per_track: u16,
    vendor_unique: [u16; 3],
    serial_number: [u16; 10],
    buffer_type: u16,
    buffer_size: u16,
    ecc_bytes: u16,
    firmware_revision: [u16; 4],
    model_number: [u16; 20],
    max_sectors_per_int: u16,
    reserved2: u16,
    capabilities: [u16; 2],
    reserved3: u16,
    pio_cycle_timing: u16,
    dma_cycle_timing: u16,
    current_field_validity: u16,
    current_cylinders: u16,
    current_heads: u16,
    current_sectors: u16,
    current_capacity: u16,
    multi_sector_setting: u16,
    total_sectors_28: u32,
    single_word_dma: u16,
    multi_word_dma: u16,
    advanced_pio_modes: u16,
    reserved4: u16,
    min_multi_word_dma_cycle: u16,
    recommended_multi_word_dma_cycle: u16,
    min_pio_cycle_no_flow: u16,
    min_pio_cycle_flow: u16,
    reserved5: [u16; 6],
    queue_depth: u16,
    sata_capabilities: u16,
    sata_features_supported: u16,
    sata_features_enabled: u16,
    major_version: u16,
    minor_version: u16,
    command_set_supported: [u16; 3],
    command_set_enabled: [u16; 3],
    command_set_default: [u16; 3],
    ultra_dma_modes: u16,
    time_security_erase: u16,
    time_enhanced_security_erase: u16,
    current_apm_level: u16,
    master_password_revision: u16,
    hardware_reset_result: u16,
    current_acoustic_value: u16,
    recommended_acoustic_value: u16,
    reserved6: [u16; 28],
    transport_major: u16,
    transport_minor: u16,
    reserved7: [u16; 37],
}

pub struct AhciController {
    hba: *mut HbaMem,
    ports: [Option<AhciPort>; MAX_PORTS],
    pub num_ports: u8,
}

struct AhciPort {
    port_index: u8,
    port_mmio: *mut HbaPort,
    cmd_list: *mut HbaCmdHeader,
    fis_base: *mut u8,
    cmd_tables: *mut u8,
    ident: IdentifyData,
    sector_size: u32,
    total_sectors: u64,
}

impl AhciController {
    pub unsafe fn new(device: &PciDevice, frames: &mut FrameAllocator<'_>, vmm: &mut VirtualMemory) -> Result<Self, AhciError> {
        let bar5 = device.bar[5];
        if bar5 & 1 == 0 {
            return Err(AhciError::InvalidBar);
        }
        let hba_base = (bar5 & 0xFFFF_FFFC) as u64;

        vmm.map_frame(hba_base, hba_base, frames)
            .ok_or(AhciError::MappingFailed)?;

        let hba = hba_base as *mut HbaMem;
        let cap = (*hba).cap;
        let num_ports = (cap & 0x1F) as u8 + 1;
        let pi = (*hba).pi;

        (*hba).ghc |= HBA_GHC_AE | HBA_GHC_IE;

        let mut controller = Self {
            hba,
            ports: core::array::from_fn(|_| None),
            num_ports,
        };

        for i in 0..num_ports as usize {
            if pi & (1 << i) == 0 {
                continue;
            }
            let port_mmio = &mut (*hba).ports[i] as *mut HbaPort;
            if let Ok(port) = Self::init_port(i as u8, port_mmio, frames, vmm) {
                controller.ports[i] = Some(port);
            }
        }

        Ok(controller)
    }

    unsafe fn init_port(port_index: u8, port_mmio: *mut HbaPort, frames: &mut FrameAllocator<'_>, vmm: &mut VirtualMemory) -> Result<AhciPort, AhciError> {
        let port = &mut *port_mmio;

        if port.ssts & SSTS_DET_PRESENT != SSTS_DET_PRESENT {
            return Err(AhciError::NoDevice);
        }
        if port.sig == SIG_PM || port.sig == SIG_SEMB {
            return Err(AhciError::UnsupportedDevice);
        }

        port.cmd &= !CMD_ST;
        while port.cmd & (CMD_CLO | CMD_FRE) != 0 {
            core::hint::spin_loop();
        }

        let port_mem_frames = (PORT_MEM_SIZE + 4095) / 4096;
        let mut port_mem_base = 0u64;
        for i in 0..port_mem_frames {
            let frame = frames.allocate_frame().ok_or(AhciError::OutOfMemory)?;
            let virt_addr = port_mem_base + i as u64 * 4096;
            vmm.map_frame(virt_addr, frame, frames)
                .ok_or(AhciError::MappingFailed)?;
        }

        ptr::write_bytes(port_mem_base as *mut u8, 0, PORT_MEM_SIZE);

        let fis_base = port_mem_base as *mut u8;
        let cmd_list = (port_mem_base + CMD_LIST_OFFSET as u64) as *mut HbaCmdHeader;
        let cmd_tables = (port_mem_base + CMD_TABLE_OFFSET as u64) as *mut u8;

        port.clb = port_mem_base as u32;
        port.clbu = (port_mem_base >> 32) as u32;
        port.fb = (port_mem_base + RX_FIS_OFFSET as u64) as u32;
        port.fbu = ((port_mem_base + RX_FIS_OFFSET as u64) >> 32) as u32;

        for i in 0..CMD_SLOTS {
            let cmd_header = &mut *cmd_list.add(i);
            let table_addr = port_mem_base + CMD_TABLE_OFFSET as u64 + i as u64 * CMD_TABLE_SIZE as u64;
            cmd_header.ctba = table_addr as u32;
            cmd_header.ctbau = (table_addr >> 32) as u32;
            cmd_header.prdtl = 1;
        }

        port.cmd |= CMD_FRE | CMD_ASP | CMD_ALPE | CMD_DLAE;
        port.cmd |= CMD_ST;

        let ident = Self::identify_device(port_mmio, cmd_list, cmd_tables)?;
        let sector_size = 512;
        let total_sectors = if ident.command_set_supported[1] & (1 << 10) != 0 {
            u64::from(ident.total_sectors_28)
        } else {
            0
        };

        Ok(AhciPort {
            port_index,
            port_mmio,
            cmd_list,
            fis_base,
            cmd_tables,
            ident,
            sector_size,
            total_sectors,
        })
    }

    unsafe fn identify_device(
        port_mmio: *mut HbaPort,
        cmd_list: *mut HbaCmdHeader,
        cmd_tables: *mut u8,
    ) -> Result<IdentifyData, AhciError> {
        let port = &mut *port_mmio;
        let slot = Self::find_free_slot(port)?;
        let cmd_header = &mut *cmd_list.add(slot as usize);
        let cmd_table = cmd_tables.add(slot as usize * CMD_TABLE_SIZE) as *mut HbaCmdTable;

        ptr::write_bytes(cmd_table, 0, CMD_TABLE_SIZE);

        let fis = (*cmd_table).cfis.as_mut_ptr() as *mut FisRegH2D;
        (*fis).fis_type = FIS_TYPE_REG_H2D;
        (*fis).pmport_c = 0x80;
        (*fis).command = CMD_IDENTIFY;
        (*fis).device = 0x40;
        (*fis).countl = 1;

        let identify_buffer = crate::kernel::memory::frame_allocator::FrameAllocator::new(
            crate::kernel::BootInfo::parse(core::ptr::null()).unwrap().memory_map(),
            crate::kernel::boot_info::MemoryRegion { base: 0, length: 0, kind: 0 },
            crate::kernel::boot_info::MemoryRegion { base: 0, length: 0, kind: 0 },
            None,
        ).allocate_frame().ok_or(AhciError::OutOfMemory)?;

        let prdt = &mut (*cmd_table).prdt[0];
        prdt.dba = identify_buffer as u32;
        prdt.dbau = (identify_buffer >> 32) as u32;
        prdt.dbc = 0x80000 | (512 - 1);

        cmd_header.cfl = 5;
        cmd_header.w = 0;
        cmd_header.prdtl = 1;

        port.ci = 1 << slot;

        let timeout = 1_000_000;
        for _ in 0..timeout {
            if port.ci & (1 << slot) == 0 {
                break;
            }
            core::hint::spin_loop();
        }

        if port.ci & (1 << slot) != 0 {
            return Err(AhciError::Timeout);
        }

        if port.is_ & (1 << 30) != 0 {
            return Err(AhciError::DeviceError);
        }

        let ident = ptr::read(identify_buffer as *const IdentifyData);
        Ok(ident)
    }

    unsafe fn find_free_slot(port: &mut HbaPort) -> Result<u8, AhciError> {
        for i in 0..CMD_SLOTS {
            if port.ci & (1 << i) == 0 && port.sact & (1 << i) == 0 {
                return Ok(i as u8);
            }
        }
        Err(AhciError::NoFreeSlot)
    }

    pub fn read_sectors(&mut self, port_index: u8, lba: u64, count: u32, buffer: *mut u8) -> Result<(), AhciError> {
        let port = self.ports[port_index as usize].as_mut().ok_or(AhciError::PortNotInitialized)?;
        unsafe { Self::execute_command(port, lba, count, buffer, CMD_READ_DMA_EXT, true) }
    }

    pub fn write_sectors(&mut self, port_index: u8, lba: u64, count: u32, buffer: *const u8) -> Result<(), AhciError> {
        let port = self.ports[port_index as usize].as_mut().ok_or(AhciError::PortNotInitialized)?;
        unsafe { Self::execute_command(port, lba, count, buffer as *mut u8, CMD_WRITE_DMA_EXT, false) }
    }

    unsafe fn execute_command(
        port: &mut AhciPort,
        lba: u64,
        count: u32,
        buffer: *mut u8,
        command: u8,
        is_read: bool,
    ) -> Result<(), AhciError> {
        let slot = Self::find_free_slot(&mut *port.port_mmio)?;
        let cmd_header = &mut *port.cmd_list.add(slot as usize);
        let cmd_table = port.cmd_tables.add(slot as usize * CMD_TABLE_SIZE) as *mut HbaCmdTable;

        ptr::write_bytes(cmd_table, 0, CMD_TABLE_SIZE);

        let fis = (*cmd_table).cfis.as_mut_ptr() as *mut FisRegH2D;
        (*fis).fis_type = FIS_TYPE_REG_H2D;
        (*fis).pmport_c = 0x80;
        (*fis).command = command;
        (*fis).lba0 = (lba & 0xFF) as u8;
        (*fis).lba1 = ((lba >> 8) & 0xFF) as u8;
        (*fis).lba2 = ((lba >> 16) & 0xFF) as u8;
        (*fis).lba3 = ((lba >> 24) & 0xFF) as u8;
        (*fis).lba4 = ((lba >> 32) & 0xFF) as u8;
        (*fis).lba5 = ((lba >> 40) & 0xFF) as u8;
        (*fis).device = 0x40;
        (*fis).countl = (count & 0xFF) as u8;
        (*fis).counth = ((count >> 8) & 0xFF) as u8;

        let prdt = &mut (*cmd_table).prdt[0];
        prdt.dba = buffer as u32;
        prdt.dbau = ((buffer as u64) >> 32) as u32;
        prdt.dbc = 0x80000 | (count * 512 - 1);

        cmd_header.cfl = 5;
        cmd_header.w = if is_read { 0 } else { 1 };
        cmd_header.prdtl = 1;

        let port_mmio = &mut *port.port_mmio;
        port_mmio.ci = 1 << slot;

        let timeout = 10_000_000;
        for _ in 0..timeout {
            if port_mmio.ci & (1 << slot) == 0 {
                break;
            }
            core::hint::spin_loop();
        }

        if port_mmio.ci & (1 << slot) != 0 {
            return Err(AhciError::Timeout);
        }

        if port_mmio.is_ & (1 << 30) != 0 {
            return Err(AhciError::DeviceError);
        }

        Ok(())
    }

    pub fn port_info(&self, port_index: u8) -> Option<PortInfo> {
        self.ports[port_index as usize].as_ref().map(|p| {
            let mut model_bytes = [0u8; 40];
            for i in 0..40 {
                let word = p.ident.model_number[i / 2];
                model_bytes[i] = if i % 2 == 0 {
                    (word & 0xFF) as u8
                } else {
                    (word >> 8) as u8
                };
            }
            PortInfo {
                port_index: p.port_index,
                sector_size: p.sector_size,
                total_sectors: p.total_sectors,
                model: model_bytes,
            }
        })
    }
}

#[derive(Debug)]
pub struct PortInfo {
    pub port_index: u8,
    pub sector_size: u32,
    pub total_sectors: u64,
    pub model: [u8; 40],
}

#[derive(Clone, Copy, Debug)]
pub enum AhciError {
    InvalidBar,
    MappingFailed,
    NoDevice,
    UnsupportedDevice,
    OutOfMemory,
    Timeout,
    DeviceError,
    NoFreeSlot,
    PortNotInitialized,
}