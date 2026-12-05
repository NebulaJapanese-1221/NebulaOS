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
use core::ptr;
use core::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

const PIC1_COMMAND: u16 = 0x20;
const PIC1_DATA: u16 = 0x21;
const PIC2_COMMAND: u16 = 0xA0;
const PIC2_DATA: u16 = 0xA1;
const PIT_CHANNEL_0: u16 = 0x40;
const PIT_COMMAND: u16 = 0x43;
const INPUT_QUEUE_SIZE: usize = 256;

struct ByteQueue {
    bytes: [AtomicU8; INPUT_QUEUE_SIZE],
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl ByteQueue {
    const fn new() -> Self {
        Self {
            bytes: [const { AtomicU8::new(0) }; INPUT_QUEUE_SIZE],
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    fn push(&self, byte: u8) {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head.wrapping_sub(tail) >= INPUT_QUEUE_SIZE {
            return;
        }
        self.bytes[head % INPUT_QUEUE_SIZE].store(byte, Ordering::Relaxed);
        self.head.store(head.wrapping_add(1), Ordering::Release);
    }

    fn pop(&self) -> Option<u8> {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail == head {
            return None;
        }
        let byte = self.bytes[tail % INPUT_QUEUE_SIZE].load(Ordering::Relaxed);
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        Some(byte)
    }
}

static KEYBOARD_BYTES: ByteQueue = ByteQueue::new();
static MOUSE_BYTES: ByteQueue = ByteQueue::new();
static TICKS: AtomicUsize = AtomicUsize::new(0);

extern "C" {
    static irq_stub_table: [u64; 16];
}

pub unsafe fn initialize() {
    let offsets = ptr::addr_of!(irq_stub_table).cast::<u64>();
    let idt = super::exceptions::idt_entries();
    for irq in 0..16usize {
        let handler = ptr::read_unaligned(offsets.add(irq));
        idt.add(32 + irq).write(super::exceptions::make_interrupt_gate(handler));
    }
    super::exceptions::load_idt();

    outb(PIC1_COMMAND, 0x11);
    io_wait();
    outb(PIC2_COMMAND, 0x11);
    io_wait();
    outb(PIC1_DATA, 0x20);
    io_wait();
    outb(PIC2_DATA, 0x28);
    io_wait();
    outb(PIC1_DATA, 0x04);
    io_wait();
    outb(PIC2_DATA, 0x02);
    io_wait();
    outb(PIC1_DATA, 0x01);
    io_wait();
    outb(PIC2_DATA, 0x01);
    io_wait();

    outb(PIC1_DATA, 0xF8);
    outb(PIC2_DATA, 0xFF);

    let divisor = 11_932u16;
    outb(PIT_COMMAND, 0x36);
    outb(PIT_CHANNEL_0, divisor as u8);
    outb(PIT_CHANNEL_0, (divisor >> 8) as u8);
}

pub unsafe fn enable_ps2_irqs(mouse_present: bool) {
    let mut master_mask = 0xF8u8;
    let mut slave_mask = 0xFFu8;
    if mouse_present {
        master_mask &= !(1 << 2);
        slave_mask &= !(1 << 4);
    }
    outb(PIC1_DATA, master_mask);
    outb(PIC2_DATA, slave_mask);
}

pub unsafe fn enable_timer_only() {
    outb(PIC1_DATA, 0xF8);
    outb(PIC2_DATA, 0xFF);
}

pub fn enable() {
    unsafe { asm!("sti", options(nomem, nostack)); }
}

pub fn ticks() -> usize {
    TICKS.load(Ordering::Acquire)
}

pub fn wait_ticks(count: usize) {
    let start = ticks();
    while ticks().wrapping_sub(start) < count {
        unsafe { asm!("hlt", options(nomem, nostack)); }
    }
}

pub fn keyboard_byte() -> Option<u8> {
    KEYBOARD_BYTES.pop()
}

pub fn mouse_byte() -> Option<u8> {
    MOUSE_BYTES.pop()
}

#[no_mangle]
pub extern "C" fn kernel_irq_dispatch(vector: u64) {
    match vector {
        32 => {
            TICKS.fetch_add(1, Ordering::Release);
        }
        33 => KEYBOARD_BYTES.push(unsafe { inb(0x60) }),
        44 => MOUSE_BYTES.push(unsafe { inb(0x60) }),
        _ => {}
    }

    unsafe {
        if vector >= 40 {
            outb(PIC2_COMMAND, 0x20);
        }
        outb(PIC1_COMMAND, 0x20);
    }
}

unsafe fn outb(port: u16, value: u8) {
    asm!("out dx, al", in("dx") port, in("al") value, options(nomem, nostack, preserves_flags));
}

unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    asm!("in al, dx", in("dx") port, out("al") value, options(nomem, nostack, preserves_flags));
    value
}

unsafe fn io_wait() {
    outb(0x80, 0);
}
