use lazy_static::lazy_static;
use pc_keyboard::{layouts, DecodedKey, HandleControl, KeyCode, Keyboard, ScancodeSet1};
use spin::Mutex;
use x86_64::instructions::port::Port;
use crate::interrupts::INPUT_QUEUE;

lazy_static! {
    static ref USB_PREVIOUS_KEYS: Mutex<[u8; 6]> = Mutex::new([0; 6]);
}

#[cfg(feature = "qwerty")]
lazy_static! {
    pub static ref KEYBOARD: Mutex<Keyboard<layouts::Us104Key, ScancodeSet1>> = Mutex::new(Keyboard::new(
        layouts::Us104Key,
        ScancodeSet1,
        HandleControl::MapLettersToUnicode
    ));
}

pub fn init() {
    crate::interrupts::set_irq_handler(1, interrupt_handler);
}

fn read_scancode() -> u8 {
    let mut port = Port::new(0x60);
    unsafe { port.read() }
}

fn interrupt_handler() {
    let mut keyboard = KEYBOARD.lock();
    let scancode = read_scancode();
    if let Ok(Some(key_event)) = keyboard.add_byte(scancode) {
        if let Some(key) = keyboard.process_keyevent(key_event) {
            let c = match key {
                DecodedKey::Unicode(c)    => c,
                DecodedKey::RawKey(kc)    => match kc {
                    KeyCode::ArrowLeft  => '<',
                    KeyCode::ArrowUp    => '^',
                    KeyCode::ArrowRight => '>',
                    KeyCode::ArrowDown  => 'v',
                    KeyCode::F1         => '\u{f1}',
                    _                   => return,
                }

                pub fn handle_usb_boot_report(report: &[u8]) {
                    if report.len() < 8 {
                        return;
                    }

                    let shifted = report[0] & ((1 << 1) | (1 << 5)) != 0;
                    let mut previous = USB_PREVIOUS_KEYS.lock();
                    for usage in report[2..8].iter().copied().filter(|usage| *usage != 0) {
                        if previous.contains(&usage) {
                            continue;
                        }
                        let Some(character) = usb_usage_to_ascii(usage, shifted) else {
                            continue;
                        };
                        if INPUT_QUEUE.lock().push_back(character).is_err() {
                            crate::serial_print!("keyboard input queue is full\n");
                            break;
                        }
                    }
                    previous.copy_from_slice(&report[2..8]);
                }

                fn usb_usage_to_ascii(usage: u8, shifted: bool) -> Option<u8> {
                    let character = match usage {
                        4..=29 => {
                            let letter = b'a' + (usage - 4);
                            if shifted {
                                letter.to_ascii_uppercase()
                            } else {
                                letter
                            }
                        }
                        30..=38 => {
                            if shifted {
                                b"!@#$%^&*("[usize::from(usage - 30)]
                            } else {
                                b'1' + (usage - 30)
                            }
                        }
                        39 => if shifted { b')' } else { b'0' },
                        40 => b'\n',
                        41 => 0x1B,
                        42 => 0x08,
                        43 => b'\t',
                        44 => b' ',
                        45 => if shifted { b'_' } else { b'-' },
                        46 => if shifted { b'+' } else { b'=' },
                        47 => if shifted { b'{' } else { b'[' },
                        48 => if shifted { b'}' } else { b']' },
                        49 => if shifted { b'|' } else { b'\\' },
                        51 => if shifted { b':' } else { b';' },
                        52 => if shifted { b'"' } else { b'\'' },
                        53 => if shifted { b'~' } else { b'`' },
                        54 => if shifted { b'<' } else { b',' },
                        55 => if shifted { b'>' } else { b'.' },
                        56 => if shifted { b'?' } else { b'/' },
                        58 => 0xF1,
                        79 => b'>',
                        80 => b'<',
                        81 => b'v',
                        82 => b'^',
                        _ => return None,
                    };
                    Some(character)
                }
            };
            // Instead of writing to the console, I put the char in the input queue:
            if INPUT_QUEUE.lock().push_back(c as u8).is_err() {
                crate::serial_print!("keyboard input queue is full\n");
            }
        }
    }
}