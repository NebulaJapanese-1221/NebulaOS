use core::fmt::{self, Write};
use core::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

const LOG_CAPACITY: usize = 4096;
static LOG_BYTES: [AtomicU8; LOG_CAPACITY] = [const { AtomicU8::new(0) }; LOG_CAPACITY];
static LOG_HEAD: AtomicUsize = AtomicUsize::new(0);

pub fn record(bytes: &[u8]) {
    for &byte in bytes {
        let position = LOG_HEAD.fetch_add(1, Ordering::Relaxed);
        LOG_BYTES[position % LOG_CAPACITY].store(byte, Ordering::Release);
    }
}

pub fn snapshot(output: &mut [u8]) -> usize {
    let head = LOG_HEAD.load(Ordering::Acquire);
    let count = output.len().min(head.min(LOG_CAPACITY));
    let start = head.saturating_sub(count);
    for (index, destination) in output[..count].iter_mut().enumerate() {
        *destination = LOG_BYTES[(start + index) % LOG_CAPACITY].load(Ordering::Acquire);
    }
    count
}

pub fn record_panic(info: &core::panic::PanicInfo<'_>) {
    let mut writer = LogWriter;
    let _ = writeln!(writer, "\r\nKERNEL PANIC: {}", info);
}

pub fn record_exception(vector: u64, error: u64, rip: u64, fault_address: u64) {
    record(b"\r\nFAULT vector=");
    record_hex(vector);
    record(b" error=");
    record_hex(error);
    record(b" rip=");
    record_hex(rip);
    if vector == 14 {
        record(b" cr2=");
        record_hex(fault_address);
    }
    record(b"\r\n");
}

pub fn record_hex(value: u64) {
    record(b"0x");
    for shift in (0..16).rev() {
        let digit = ((value >> (shift * 4)) & 0xF) as u8;
        let byte = if digit < 10 { b'0' + digit } else { b'A' + digit - 10 };
        record(&[byte]);
    }
}

struct LogWriter;

impl Write for LogWriter {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        record(text.as_bytes());
        Ok(())
    }
}