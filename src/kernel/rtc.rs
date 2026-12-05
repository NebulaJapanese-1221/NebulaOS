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
use core::sync::atomic::{AtomicU64, Ordering};

const CMOS_ADDRESS: u16 = 0x70;
const CMOS_DATA: u16 = 0x71;

static UNIX_TIMESTAMP: AtomicU64 = AtomicU64::new(0);

fn cmos_read(reg: u8) -> u8 {
    unsafe {
        asm!(
            "out dx, al",
            in("dx") CMOS_ADDRESS,
            in("al") reg,
        );
        let value: u8;
        asm!(
            "in al, dx",
            in("dx") CMOS_DATA,
            out("al") value,
        );
        value
    }
}

fn cmos_write(reg: u8, value: u8) {
    unsafe {
        asm!(
            "out dx, al",
            in("dx") CMOS_ADDRESS,
            in("al") reg,
        );
        asm!(
            "out dx, al",
            in("dx") CMOS_DATA,
            in("al") value,
        );
    }
}

fn bcd_to_binary(bcd: u8) -> u8 {
    (bcd & 0x0F) + ((bcd >> 4) * 10)
}

#[derive(Clone, Copy, Debug)]
pub struct DateTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub century: u8,
}

fn read_rtc() -> DateTime {
    let mut retries = 0;
    loop {
        let status_b = cmos_read(0x0B);
        if status_b & 0x80 != 0 {
            break;
        }
        retries += 1;
        if retries > 1000 {
            break;
        }
    }

    let second = cmos_read(0x00);
    let minute = cmos_read(0x02);
    let hour = cmos_read(0x04);
    let day = cmos_read(0x07);
    let month = cmos_read(0x08);
    let year = cmos_read(0x09);
    let century = cmos_read(0x32);

    let status_b = cmos_read(0x0B);
    let is_bcd = status_b & 0x04 == 0;
    let is_12h = status_b & 0x02 == 0;

    let second = if is_bcd { bcd_to_binary(second) } else { second };
    let minute = if is_bcd { bcd_to_binary(minute) } else { minute };
    let hour = if is_bcd { bcd_to_binary(hour) } else { hour };
    let day = if is_bcd { bcd_to_binary(day) } else { day };
    let month = if is_bcd { bcd_to_binary(month) } else { month };
    let year = if is_bcd { bcd_to_binary(year) } else { year };
    let century = if is_bcd { bcd_to_binary(century) } else { century };

    let mut hour = hour;
    if is_12h {
        let pm = hour & 0x80 != 0;
        hour &= 0x7F;
        if pm && hour != 12 {
            hour += 12;
        } else if !pm && hour == 12 {
            hour = 0;
        }
    }

    DateTime {
        year: (century as u16 * 100) + year as u16,
        month,
        day,
        hour,
        minute,
        second,
        century,
    }
}

fn is_leap_year(year: u16) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        1 => 31,
        2 => if is_leap_year(year) { 29 } else { 28 },
        3 => 31,
        4 => 30,
        5 => 31,
        6 => 30,
        7 => 31,
        8 => 31,
        9 => 30,
        10 => 31,
        11 => 30,
        12 => 31,
        _ => 0,
    }
}

fn datetime_to_timestamp(dt: DateTime) -> u64 {
    let mut days = 0u64;

    for y in 1970..dt.year {
        days += if is_leap_year(y) { 366 } else { 365 };
    }

    for m in 1..dt.month {
        days += days_in_month(dt.year, m) as u64;
    }

    days += (dt.day as u64).saturating_sub(1);

    days * 86400 + dt.hour as u64 * 3600 + dt.minute as u64 * 60 + dt.second as u64
}

pub fn initialize() {
    let dt = read_rtc();
    let timestamp = datetime_to_timestamp(dt);
    UNIX_TIMESTAMP.store(timestamp, Ordering::Release);
}

pub fn current_timestamp() -> u64 {
    UNIX_TIMESTAMP.load(Ordering::Acquire)
}

pub fn current_datetime() -> DateTime {
    read_rtc()
}

pub fn timestamp_to_datetime(mut timestamp: u64) -> DateTime {
    let mut year = 1970u16;
    loop {
        let days_in_year = if is_leap_year(year) { 366 } else { 365 };
        if timestamp >= days_in_year * 86400 {
            timestamp -= days_in_year * 86400;
            year += 1;
        } else {
            break;
        }
    }

    let mut month = 1u8;
    loop {
        let dim = days_in_month(year, month) as u64;
        if timestamp >= dim * 86400 {
            timestamp -= dim * 86400;
            month += 1;
        } else {
            break;
        }
    }

    let day = (timestamp / 86400) as u8 + 1;
    timestamp %= 86400;
    let hour = (timestamp / 3600) as u8;
    timestamp %= 3600;
    let minute = (timestamp / 60) as u8;
    let second = (timestamp % 60) as u8;

    DateTime {
        year,
        month,
        day,
        hour,
        minute,
        second,
        century: (year / 100) as u8,
    }
}

pub fn format_timestamp(timestamp: u64) -> [u8; 20] {
    let dt = timestamp_to_datetime(timestamp);
    let mut buf = [0u8; 20];
    let s = alloc::format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second);
    let bytes = s.as_bytes();
    buf[..bytes.len().min(20)].copy_from_slice(&bytes[..bytes.len().min(20)]);
    buf
}