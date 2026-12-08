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

const CONFIG_ADDRESS: u16 = 0xCF8;
const CONFIG_DATA: u16 = 0xCFC;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PciAddress {
    pub bus: u8,
    pub device: u8,
    pub function: u8,
}

impl PciAddress {
    pub const fn new(bus: u8, device: u8, function: u8) -> Self {
        Self { bus, device, function }
    }

    fn config_address(&self, offset: u8) -> u32 {
        0x8000_0000
            | ((self.bus as u32) << 16)
            | ((self.device as u32) << 11)
            | ((self.function as u32) << 8)
            | ((offset as u32) & 0xFC)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PciDevice {
    pub address: PciAddress,
    pub vendor_id: u16,
    pub device_id: u16,
    pub class_code: u8,
    pub subclass: u8,
    pub prog_if: u8,
    pub revision: u8,
    pub header_type: u8,
    pub bar: [u32; 6],
    pub interrupt_line: u8,
    pub interrupt_pin: u8,
}

pub fn read_config_dword(address: PciAddress, offset: u8) -> u32 {
    let mut result: u32;
    unsafe {
        asm!(
            "out dx, eax",
            "in eax, dx",
            in("dx") CONFIG_ADDRESS,
            in("eax") address.config_address(offset),
            lateout("eax") result
        )
    }
    result
}

pub fn write_config_dword(address: PciAddress, offset: u8, value: u32) {
    unsafe {
        asm!(
            "out dx, eax",
            in("dx") CONFIG_ADDRESS,
            in("eax") address.config_address(offset),
        );
        asm!(
            "out dx, eax",
            in("dx") CONFIG_DATA,
            in("eax") value,
        );
    }
}

pub fn read_config_word(address: PciAddress, offset: u8) -> u16 {
    let dword = read_config_dword(address, offset & !1);
    ((dword >> ((offset & 1) * 16)) & 0xFFFF) as u16
}

pub fn read_config_byte(address: PciAddress, offset: u8) -> u8 {
    let dword = read_config_dword(address, offset & !3);
    ((dword >> ((offset & 3) * 8)) & 0xFF) as u8
}

fn probe_device(address: PciAddress) -> Option<PciDevice> {
    let vendor_id = read_config_word(address, 0x00);
    if vendor_id == 0xFFFF {
        return None;
    }

    let device_id = read_config_word(address, 0x02);
    let class_code = read_config_byte(address, 0x0B);
    let subclass = read_config_byte(address, 0x0A);
    let prog_if = read_config_byte(address, 0x09);
    let revision = read_config_byte(address, 0x08);
    let header_type = read_config_byte(address, 0x0E);

    let mut bar = [0u32; 6];
    for i in 0..6 {
        bar[i] = read_config_dword(address, 0x10 + i as u8 * 4);
    }

    let interrupt_line = read_config_byte(address, 0x3C);
    let interrupt_pin = read_config_byte(address, 0x3D);

    Some(PciDevice {
        address,
        vendor_id,
        device_id,
        class_code,
        subclass,
        prog_if,
        revision,
        header_type,
        bar,
        interrupt_line,
        interrupt_pin,
    })
}

fn probe_function(bus: u8, device: u8, function: u8, devices: &mut heapless::Vec<PciDevice, 64>) {
    let address = PciAddress::new(bus, device, function);
    if let Some(dev) = probe_device(address) {
        let _ = devices.push(dev);
        if function == 0 && dev.header_type & 0x80 != 0 {
            for f in 1..8 {
                probe_function(bus, device, f, devices);
            }
        }
    }
}

pub fn enumerate() -> heapless::Vec<PciDevice, 64> {
    let mut devices = heapless::Vec::new();
    for bus in 0..=255 {
        for device in 0..32 {
            probe_function(bus, device, 0, &mut devices);
        }
    }
    devices
}

pub fn find_device(class_code: u8, subclass: u8, prog_if: u8) -> Option<PciDevice> {
    for dev in enumerate() {
        if dev.class_code == class_code && dev.subclass == subclass && dev.prog_if == prog_if {
            return Some(dev);
        }
    }
    None
}

pub fn find_ahci_controller() -> Option<PciDevice> {
    find_device(0x01, 0x06, 0x01)
}

pub fn enable_bus_master(device: &PciDevice) {
    let cmd = read_config_word(device.address, 0x04);
    write_config_dword(device.address, 0x04, (cmd | 0x0004) as u32);
}

pub fn enable_memory_space(device: &PciDevice) {
    let cmd = read_config_word(device.address, 0x04);
    write_config_dword(device.address, 0x04, (cmd | 0x0002) as u32);
}

pub fn enable_io_space(device: &PciDevice) {
    let cmd = read_config_word(device.address, 0x04);
    write_config_dword(device.address, 0x04, (cmd | 0x0001) as u32);
}

pub fn bar_base_address(bar: u32) -> u64 {
    if bar & 1 == 0 {
        (bar & 0xFFFFFFF0) as u64
    } else {
        ((bar & 0xFFFFFFFC) as u64) | 0xFFFF_FFFF_0000_0000
    }
}

pub fn bar_size(bar: u32) -> u64 {
    if bar & 1 == 0 {
        (! (bar & 0xFFFFFFF0) + 1) as u64
    } else {
        (! (bar & 0xFFFFFFFC) + 1) as u64
    }
}