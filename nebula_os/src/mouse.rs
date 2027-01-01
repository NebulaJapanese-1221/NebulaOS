use lazy_static::lazy_static;
use spin::Mutex;
use x86_64::instructions::port::Port;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseSnapshot {
    pub x: usize,
    pub y: usize,
    pub buttons: u8,
}

struct MouseState {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    buttons: u8,
    packet: [u8; 3],
    packet_len: usize,
}

lazy_static! {
    static ref MOUSE_STATE: Mutex<MouseState> = Mutex::new(MouseState {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        buttons: 0,
        packet: [0; 3],
        packet_len: 0,
    });
}

pub fn init(width: usize, height: usize) -> Result<(), &'static str> {
    if width == 0 || height == 0 {
        return Err("Framebuffer dimensions are empty");
    }

    {
        let mut state = MOUSE_STATE.lock();
        state.width = width;
        state.height = height;
        state.x = width / 2;
        state.y = height / 2;
    }

    controller_command(0xA8)?;
    controller_command(0x20)?;
    let command_byte = wait_for_output()?;
    controller_command(0x60)?;
    wait_for_input()?;
    unsafe {
        Port::<u8>::new(0x60).write((command_byte | 0x02) & !0x20);
    }

    mouse_command(0xF6)?;
    mouse_command(0xF4)?;
    crate::interrupts::set_irq_handler(12, interrupt_handler);
    Ok(())
}

pub fn snapshot() -> MouseSnapshot {
    x86_64::instructions::interrupts::without_interrupts(|| {
        let state = MOUSE_STATE.lock();
        MouseSnapshot {
            x: state.x,
            y: state.y,
            buttons: state.buttons,
        }
    })
}

pub fn handle_usb_boot_report(report: &[u8]) {
    if report.len() < 3 {
        return;
    }
    let mut state = MOUSE_STATE.lock();
    apply_packet(
        &mut state,
        [0x08 | (report[0] & 0x07), report[1], report[2]],
    );
}

fn controller_command(command: u8) -> Result<(), &'static str> {
    wait_for_input()?;
    unsafe {
        Port::<u8>::new(0x64).write(command);
    }
    Ok(())
}

fn mouse_command(command: u8) -> Result<(), &'static str> {
    wait_for_input()?;
    unsafe {
        Port::<u8>::new(0x64).write(0xD4);
    }
    wait_for_input()?;
    unsafe {
        Port::<u8>::new(0x60).write(command);
    }
    let acknowledgement = wait_for_aux_output()?;
    if acknowledgement == 0xFA {
        Ok(())
    } else {
        Err("PS/2 mouse did not acknowledge a command")
    }
}

fn wait_for_input() -> Result<(), &'static str> {
    for _ in 0..100_000 {
        let status = unsafe { Port::<u8>::new(0x64).read() };
        if status & 0x02 == 0 {
            return Ok(());
        }
    }
    Err("PS/2 controller input buffer timed out")
}

fn wait_for_output() -> Result<u8, &'static str> {
    for _ in 0..100_000 {
        let status = unsafe { Port::<u8>::new(0x64).read() };
        if status & 0x01 != 0 {
            return Ok(unsafe { Port::<u8>::new(0x60).read() });
        }
    }
    Err("PS/2 controller output buffer timed out")
}

fn wait_for_aux_output() -> Result<u8, &'static str> {
    for _ in 0..100_000 {
        let status = unsafe { Port::<u8>::new(0x64).read() };
        if status & 0x21 == 0x21 {
            return Ok(unsafe { Port::<u8>::new(0x60).read() });
        }
    }
    Err("PS/2 mouse response timed out")
}

fn interrupt_handler() {
    let status = unsafe { Port::<u8>::new(0x64).read() };
    if status & 0x21 != 0x21 {
        return;
    }
    let byte = unsafe { Port::<u8>::new(0x60).read() };

    let mut state = MOUSE_STATE.lock();
    if state.packet_len == 0 && byte & 0x08 == 0 {
        return;
    }
    let packet_index = state.packet_len;
    state.packet[packet_index] = byte;
    state.packet_len += 1;
    if state.packet_len < 3 {
        return;
    }

    let packet = state.packet;
    apply_packet(&mut state, packet);
    state.packet_len = 0;
}

fn apply_packet(state: &mut MouseState, packet: [u8; 3]) {
    let flags = packet[0];
    let delta_x = if flags & 0x40 == 0 {
        packet[1] as i8 as isize
    } else {
        0
    };
    let delta_y = if flags & 0x80 == 0 {
        packet[2] as i8 as isize
    } else {
        0
    };
    state.x =
        (state.x as isize + delta_x).clamp(0, state.width.saturating_sub(1) as isize) as usize;
    state.y =
        (state.y as isize - delta_y).clamp(0, state.height.saturating_sub(1) as isize) as usize;
    state.buttons = flags & 0x07;
}

#[cfg(test)]
mod tests {
    use super::{apply_packet, MouseState};

    fn state() -> MouseState {
        MouseState {
            x: 100,
            y: 100,
            width: 200,
            height: 200,
            buttons: 0,
            packet: [0; 3],
            packet_len: 0,
        }
    }

    #[test]
    fn packet_updates_signed_motion_and_button_state() {
        let mut state = state();
        apply_packet(&mut state, [0x09, 5, 3]);
        assert_eq!((state.x, state.y, state.buttons), (105, 97, 1));

        apply_packet(&mut state, [0x08, 0xFE, 0xFD]);
        assert_eq!((state.x, state.y, state.buttons), (103, 100, 0));
    }

    #[test]
    fn packet_clamps_pointer_and_ignores_overflowed_axes() {
        let mut state = state();
        apply_packet(&mut state, [0xC8, 0x7F, 0xFF]);
        assert_eq!((state.x, state.y), (100, 100));

        state.x = 10;
        state.y = 10;
        apply_packet(&mut state, [0x08, 0x80, 0x7F]);
        assert_eq!((state.x, state.y), (0, 0));
    }
}
