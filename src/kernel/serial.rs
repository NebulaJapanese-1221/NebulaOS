//! Serial Port Driver (COM1)

use x86_64::instructions::port::Port;
use spin::Mutex;
use lazy_static::lazy_static;
use core::fmt::Write;

lazy_static! {
    pub static ref SERIAL1: Mutex<SerialPort> = Mutex::new(SerialPort::new(0x3F8));
}

#[doc(hidden)]
pub fn _print(args: core::fmt::Arguments) {
    SERIAL1.lock().write_fmt(args).expect("Printing to serial failed");
}

pub fn init() {
    SERIAL1.lock().init();
}

pub struct SerialPort {
    data: Port<u8>,
    interrupt_enable: Port<u8>,
    fifo_control: Port<u8>,
    line_control: Port<u8>,
    modem_control: Port<u8>,
    line_status: Port<u8>,
}

impl SerialPort {
    pub const fn new(base_port: u16) -> Self {
        SerialPort {
            data: Port::new(base_port),
            interrupt_enable: Port::new(base_port + 1),
            fifo_control: Port::new(base_port + 2),
            line_control: Port::new(base_port + 3),
            modem_control: Port::new(base_port + 4),
            line_status: Port::new(base_port + 5),
        }
    }
    
    pub fn init(&mut self) {
        unsafe {
            self.interrupt_enable.write(0x00);
            self.line_control.write(0x80);
            self.data.write(0x03);
            self.interrupt_enable.write(0x00);
            self.line_control.write(0x03);
            self.fifo_control.write(0xC7);
            self.modem_control.write(0x0B);
            self.line_control.write(0x03);
        }
    }
    
    fn is_transmit_empty(&mut self) -> bool {
        unsafe { self.line_status.read() & 0x20 != 0 }
    }
    
    pub fn write(&mut self, byte: u8) {
        while !self.is_transmit_empty() {}
        unsafe { self.data.write(byte); }
    }
    
    pub fn write_string(&mut self, s: &str) {
        for byte in s.bytes() {
            self.write(byte);
        }
    }
}

impl Write for SerialPort {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.write_string(s);
        Ok(())
    }
}

#[macro_export]
macro_rules! serial_print {
    ($($arg:tt)*) => {
        $crate::serial::_print(format_args!($($arg)*));
    };
}

#[macro_export]
macro_rules! serial_println {
    () => ($crate::serial_print!("\n"));
    ($fmt:expr) => ($crate::serial_print!(concat!($fmt, "\n")));
    ($fmt:expr, $($arg:tt)*) => ($crate::serial_print!(concat!($fmt, "\n"), $($arg)*));
}