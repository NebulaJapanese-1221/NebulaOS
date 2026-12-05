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

pub struct Keyboard {
    extended: bool,
    left_shift: bool,
    right_shift: bool,
}

#[derive(Clone, Copy)]
pub struct KeyEvent {
    pub scancode: u8,
    pub extended: bool,
    pub pressed: bool,
    pub ascii: Option<u8>,
}

impl Keyboard {
    pub fn initialize() -> Result<Self, Error> {
        ps2::initialize_controller()?;
        ps2::enable_keyboard_port()?;
        ps2::write_device(false, 0xFF)?;
        expect_ack(false)?;
        if ps2::read_device_response(false)? != 0xAA {
            return Err(Error::DeviceNotAcknowledged);
        }
        ps2::write_device(false, 0xF4)?;
        expect_ack(false)?;

        Ok(Self { extended: false, left_shift: false, right_shift: false })
    }

    pub fn poll_event(&mut self) -> Option<KeyEvent> {
        loop {
            let byte = interrupts::keyboard_byte()?;
            if byte == 0xE0 {
                self.extended = true;
                continue;
            }

            let extended = core::mem::replace(&mut self.extended, false);
            let pressed = byte & 0x80 == 0;
            let scancode = byte & 0x7F;
            if !extended {
                match scancode {
                    0x2A => self.left_shift = pressed,
                    0x36 => self.right_shift = pressed,
                    _ => {}
                }
            }

            return Some(KeyEvent {
                scancode,
                extended,
                pressed,
                ascii: if pressed && !extended {
                    ascii_for_scancode(scancode, self.left_shift || self.right_shift)
                } else {
                    None
                },
            });
        }
    }
}

fn expect_ack(auxiliary: bool) -> Result<(), Error> {
    if ps2::read_device_response(auxiliary)? == 0xFA {
        Ok(())
    } else {
        Err(Error::DeviceNotAcknowledged)
    }
}

fn ascii_for_scancode(scancode: u8, shift: bool) -> Option<u8> {
    let (normal, shifted) = match scancode {
        0x02 => (b'1', b'!'),
        0x03 => (b'2', b'@'),
        0x04 => (b'3', b'#'),
        0x05 => (b'4', b'$'),
        0x06 => (b'5', b'%'),
        0x07 => (b'6', b'^'),
        0x08 => (b'7', b'&'),
        0x09 => (b'8', b'*'),
        0x0A => (b'9', b'('),
        0x0B => (b'0', b')'),
        0x0C => (b'-', b'_'),
        0x0D => (b'=', b'+'),
        0x10 => (b'q', b'Q'),
        0x11 => (b'w', b'W'),
        0x12 => (b'e', b'E'),
        0x13 => (b'r', b'R'),
        0x14 => (b't', b'T'),
        0x15 => (b'y', b'Y'),
        0x16 => (b'u', b'U'),
        0x17 => (b'i', b'I'),
        0x18 => (b'o', b'O'),
        0x19 => (b'p', b'P'),
        0x1A => (b'[', b'{'),
        0x1B => (b']', b'}'),
        0x1E => (b'a', b'A'),
        0x1F => (b's', b'S'),
        0x20 => (b'd', b'D'),
        0x21 => (b'f', b'F'),
        0x22 => (b'g', b'G'),
        0x23 => (b'h', b'H'),
        0x24 => (b'j', b'J'),
        0x25 => (b'k', b'K'),
        0x26 => (b'l', b'L'),
        0x27 => (b';', b':'),
        0x28 => (b'\'', b'"'),
        0x29 => (b'`', b'~'),
        0x2B => (b'\\', b'|'),
        0x2C => (b'z', b'Z'),
        0x2D => (b'x', b'X'),
        0x2E => (b'c', b'C'),
        0x2F => (b'v', b'V'),
        0x30 => (b'b', b'B'),
        0x31 => (b'n', b'N'),
        0x32 => (b'm', b'M'),
        0x33 => (b',', b'<'),
        0x34 => (b'.', b'>'),
        0x35 => (b'/', b'?'),
        0x39 => (b' ', b' '),
        0x1C => (b'\n', b'\n'),
        0x0E => (0x08, 0x08),
        _ => return None,
    };
    Some(if shift { shifted } else { normal })
}