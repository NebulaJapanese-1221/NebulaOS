use super::ps2::{self, Error};

pub struct Mouse {
    packet: [u8; 3],
    packet_index: usize,
}

#[derive(Clone, Copy)]
pub struct MouseEvent {
    pub delta_x: i16,
    pub delta_y: i16,
    pub buttons: u8,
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
        ps2::write_device(true, 0xF4)?;
        expect_ack()?;

        Ok(Self { packet: [0; 3], packet_index: 0 })
    }

    pub fn poll_event(&mut self) -> Option<MouseEvent> {
        loop {
            let byte = ps2::try_read_device_byte(true)?;
            if self.packet_index == 0 && byte & 0x08 == 0 {
                continue;
            }

            self.packet[self.packet_index] = byte;
            self.packet_index += 1;
            if self.packet_index < self.packet.len() {
                continue;
            }
            self.packet_index = 0;

            if self.packet[0] & 0xC0 != 0 {
                return Some(MouseEvent {
                    delta_x: 0,
                    delta_y: 0,
                    buttons: self.packet[0] & 0x07,
                });
            }

            let delta_x = signed_delta(self.packet[1], self.packet[0] & 0x10 != 0);
            let delta_y = -signed_delta(self.packet[2], self.packet[0] & 0x20 != 0);
            return Some(MouseEvent { delta_x, delta_y, buttons: self.packet[0] & 0x07 });
        }
    }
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