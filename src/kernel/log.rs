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

struct LogWriter;

impl Write for LogWriter {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        record(text.as_bytes());
        Ok(())
    }
}