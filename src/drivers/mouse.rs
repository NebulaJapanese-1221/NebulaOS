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

use super::ps2::{self, Error};
use crate::kernel::interrupts;

pub struct Mouse {
    packet: [u8; 4],
    packet_index: usize,
    packet_length: usize,
}

#[derive(Clone, Copy)]
pub struct MouseEvent {
    pub delta_x: i16,
    pub delta_y: i16,
    pub buttons: u8,
    pub scroll_delta: i8,
}

impl Mouse {
    pub fn initialize() -> Result<Self, Error> {
        ps2::initialize_controller()?;
        ps2::enable_mouse_port()?;
        ps2::write_device(true, 0xFF)?;
        expect_ack()?;
        if ps2::read_device_response(true)? != 0xAA {
            return Err(Error::DeviceNotAcknowledged);
        }
        let _device_id = ps2::read_device_response(true)?;
        let wheel_enabled = enable_wheel_packets().unwrap_or(false);
        ps2::write_device(true, 0xF4)?;
        expect_ack()?;

        Ok(Self {
            packet: [0; 4],
            packet_index: 0,
            packet_length: if wheel_enabled { 4 } else { 3 },
        })
    }

    pub fn poll_event(&mut self) -> Option<MouseEvent> {
        loop {
            let byte = interrupts::mouse_byte()?;
            if self.packet_index == 0 && byte & 0x08 == 0 {
                continue;
            }

            self.packet[self.packet_index] = byte;
            self.packet_index += 1;
            if self.packet_index < self.packet_length {
                continue;
            }
            self.packet_index = 0;

            if self.packet[0] & 0xC0 != 0 {
                return Some(MouseEvent {
                    delta_x: 0,
                    delta_y: 0,
                    buttons: self.packet[0] & 0x07,
                    scroll_delta: self.decode_scroll(),
                });
            }

            let delta_x = signed_delta(self.packet[1], self.packet[0] & 0x10 != 0);
            let delta_y = -signed_delta(self.packet[2], self.packet[0] & 0x20 != 0);
            return Some(MouseEvent {
                delta_x,
                delta_y,
                buttons: self.packet[0] & 0x07,
                scroll_delta: self.decode_scroll(),
            });
        }
    }

    fn decode_scroll(&self) -> i8 {
        if self.packet_length == 3 {
            return 0;
        }
        let nibble = (self.packet[3] & 0x0F) as i8;
        if nibble & 0x08 != 0 { nibble - 16 } else { nibble }
    }
}

fn enable_wheel_packets() -> Result<bool, Error> {
    for rate in [200, 100, 80] {
        ps2::write_device(true, 0xF3)?;
        expect_ack()?;
        ps2::write_device(true, rate)?;
        expect_ack()?;
    }
    ps2::write_device(true, 0xF2)?;
    expect_ack()?;
    Ok(ps2::read_device_response(true)? == 0x03)
}

fn expect_ack() -> Result<(), Error> {
    if ps2::read_device_response(true)? == 0xFA {
        Ok(())
    } else {
        Err(Error::DeviceNotAcknowledged)
    }
}

fn signed_delta(value: u8, negative: bool) -> i16 {
    if negative { value as i16 - 256 } else { value as i16 }
}