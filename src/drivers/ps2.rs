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

use core::hint::spin_loop;
use core::sync::atomic::{AtomicU8, Ordering};

const DATA_PORT: u16 = 0x60;
const STATUS_PORT: u16 = 0x64;
const COMMAND_PORT: u16 = 0x64;
const WAIT_LIMIT: usize = 100_000;

static CONTROLLER_STATE: AtomicU8 = AtomicU8::new(0);

#[derive(Clone, Copy)]
pub enum Error {
    Timeout,
    ControllerTestFailed,
    DeviceNotAcknowledged,
}

pub fn initialize_controller() -> Result<(), Error> {
    match CONTROLLER_STATE.load(Ordering::Acquire) {
        2 => return Ok(()),
        1 => {
            while CONTROLLER_STATE.load(Ordering::Acquire) == 1 {
                spin_loop();
            }
            return if CONTROLLER_STATE.load(Ordering::Acquire) == 2 {
                Ok(())
            } else {
                Err(Error::ControllerTestFailed)
            };
        }
        _ => {}
    }

    if CONTROLLER_STATE
        .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return initialize_controller();
    }

    let result = initialize_controller_once();
    CONTROLLER_STATE.store(if result.is_ok() { 2 } else { 0 }, Ordering::Release);
    result
}

fn initialize_controller_once() -> Result<(), Error> {
    write_command(0xAD)?;
    write_command(0xA7)?;
    flush_output();

    write_command(0xAA)?;
    if read_response(false)? != 0x55 {
        return Err(Error::ControllerTestFailed);
    }

    write_command(0x20)?;
    let mut config = read_response(false)?;
    config &= !0x03;
    config |= 0x40;
    config &= !0x30;
    write_command(0x60)?;
    write_data(config)?;
    Ok(())
}

pub fn enable_keyboard_port() -> Result<(), Error> {
    write_command(0xAE)
}

pub fn enable_mouse_port() -> Result<(), Error> {
    write_command(0xA8)
}

pub fn enable_controller_irqs(mouse_enabled: bool) -> Result<(), Error> {
    write_command(0x20)?;
    let mut config = read_response(false)?;
    config |= 0x01;
    if mouse_enabled {
        config |= 0x02;
    }
    write_command(0x60)?;
    write_data(config)
}

pub fn write_device(auxiliary: bool, value: u8) -> Result<(), Error> {
    if auxiliary {
        write_command(0xD4)?;
    }
    write_data(value)
}

pub fn read_device_response(auxiliary: bool) -> Result<u8, Error> {
    read_response(auxiliary)
}

fn write_command(value: u8) -> Result<(), Error> {
    wait_input_empty()?;
    unsafe { write_port(COMMAND_PORT, value) };
    Ok(())
}

fn write_data(value: u8) -> Result<(), Error> {
    wait_input_empty()?;
    unsafe { write_port(DATA_PORT, value) };
    Ok(())
}

fn read_response(auxiliary: bool) -> Result<u8, Error> {
    for _ in 0..WAIT_LIMIT {
        let status = unsafe { read_port(STATUS_PORT) };
        if status & 0x01 != 0 {
            let value = unsafe { read_port(DATA_PORT) };
            if (status & 0x20 != 0) == auxiliary {
                return Ok(value);
            }
        }
        spin_loop();
    }
    Err(Error::Timeout)
}

fn wait_input_empty() -> Result<(), Error> {
    for _ in 0..WAIT_LIMIT {
        if unsafe { read_port(STATUS_PORT) } & 0x02 == 0 {
            return Ok(());
        }
        spin_loop();
    }
    Err(Error::Timeout)
}

fn flush_output() {
    for _ in 0..WAIT_LIMIT {
        if unsafe { read_port(STATUS_PORT) } & 0x01 == 0 {
            break;
        }
        unsafe { read_port(DATA_PORT); }
    }
}

unsafe fn write_port(port: u16, value: u8) {
    core::arch::asm!(
        "out dx, al",
        in("dx") port,
        in("al") value,
        options(nomem, nostack, preserves_flags)
    );
}

unsafe fn read_port(port: u16) -> u8 {
    let value: u8;
    core::arch::asm!(
        "in al, dx",
        in("dx") port,
        out("al") value,
        options(nomem, nostack, preserves_flags)
    );
    value
}