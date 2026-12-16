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

pub mod boot_info;
pub mod exceptions;
pub mod fault_screen;
pub mod interrupts;
pub mod log;
pub mod framebuffer;
pub mod memory;
pub mod pci;
pub mod rtc;
pub mod acpi;
pub mod ahci;
pub mod zfs;
pub mod vfs;
pub mod serial;
pub mod vga_text;

pub use boot_info::BootInfo;
