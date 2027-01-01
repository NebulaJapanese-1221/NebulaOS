use alloc::vec::Vec;
use core::ptr;
use core::sync::atomic::{fence, Ordering};
use spin::Mutex;
use x86_64::structures::paging::{PhysFrame, Size4KiB};

const MMIO_WINDOW_SIZE: u64 = 0x1_0000;
const DMA_ADDRESS_LIMIT: u64 = 1 << 32;
const TRBS_PER_SEGMENT: u32 = 256;
const USBCMD_RUN: u32 = 1;
const USBCMD_RESET: u32 = 1 << 1;
const USBSTS_HALTED: u32 = 1;
const USBSTS_CONTROLLER_NOT_READY: u32 = 1 << 11;
const PORTSC_CONNECTED: u32 = 1;
const PORTSC_RESET: u32 = 1 << 4;
const PORTSC_RESET_CHANGE: u32 = 1 << 21;
const TRB_CYCLE: u32 = 1;
const TRB_CHAIN: u32 = 1 << 4;
const TRB_IOC: u32 = 1 << 5;
const TRB_IMMEDIATE_DATA: u32 = 1 << 6;
const TRB_TYPE_SHIFT: u32 = 10;
const TRB_TYPE_LINK: u32 = 6;
const TRB_TYPE_ENABLE_SLOT: u32 = 9;
const TRB_TYPE_ADDRESS_DEVICE: u32 = 11;
const TRB_TYPE_SETUP_STAGE: u32 = 2;
const TRB_TYPE_DATA_STAGE: u32 = 3;
const TRB_TYPE_STATUS_STAGE: u32 = 4;
const TRB_TYPE_COMMAND_COMPLETION: u32 = 33;
const TRB_TYPE_TRANSFER_EVENT: u32 = 32;
const COMPLETION_SUCCESS: u8 = 1;

static CONTROLLER: Mutex<Option<XhciController>> = Mutex::new(None);

struct DmaPage {
    frame: PhysFrame<Size4KiB>,
}

impl DmaPage {
    fn allocate() -> Result<Self, &'static str> {
        let frame = crate::memory::allocate_frame_below(DMA_ADDRESS_LIMIT)
            .ok_or("physical memory exhausted while allocating xHCI DMA memory")?;
        let virtual_address = crate::memory::phys_to_virt(frame.start_address()).as_mut_ptr::<u8>();
        unsafe {
            ptr::write_bytes(virtual_address, 0, 4096);
        }
        Ok(Self { frame })
    }

    fn physical_address(&self) -> u64 {
        self.frame.start_address().as_u64()
    }

    fn virtual_address(&self) -> *mut u8 {
        crate::memory::phys_to_virt(self.frame.start_address()).as_mut_ptr()
    }
}

struct XhciController {
    _dcbaa: DmaPage,
    command_ring: DmaPage,
    event_ring: DmaPage,
    _erst: DmaPage,
    event_index: usize,
    event_cycle: u32,
    command_index: usize,
    doorbell_offset: usize,
    runtime_offset: usize,
    mmio_base: u64,
    operational_offset: usize,
    max_ports: u8,
    context_size: usize,
    devices: Vec<UsbDevice>,
}

struct UsbDevice {
    slot_id: u8,
    root_port: u8,
    speed: u8,
    _input_context: DmaPage,
    _output_context: DmaPage,
    ep0_ring: DmaPage,
    descriptor_buffer: DmaPage,
    ep0_index: usize,
}

pub fn init() {
    let Some(inventory) = crate::hardware::inventory() else {
        crate::serial_print!("xHCI initialization skipped: PCI inventory is unavailable\n");
        return;
    };
    let Some(device) = inventory.pci_devices.iter().copied().find(is_xhci) else {
        crate::serial_print!("USB: no xHCI controller found\n");
        return;
    };

    match XhciController::initialize(device) {
        Ok(mut controller) => {
            controller.enumerate_connected_devices();
            let ports = controller.max_ports;
            let connected_ports = controller.connected_root_ports();
            let enumerated = controller.devices.len();
            *CONTROLLER.lock() = Some(controller);
            crate::serial_print!(
                "USB: xHCI running, {} root ports, connected ports {:?}, {} addressed devices\n",
                ports,
                connected_ports,
                enumerated,
            );
        }
        Err(error) => {
            crate::serial_print!("USB: xHCI initialization failed: {}\n", error);
        }
    }
}

fn is_xhci(device: &crate::hardware::PciDevice) -> bool {
    device.class == 0x0C && device.subclass == 0x03 && device.programming_interface == 0x30
}

impl XhciController {
    fn initialize(device: crate::hardware::PciDevice) -> Result<Self, &'static str> {
        crate::hardware::enable_pci_memory_and_bus_mastering(device);
        let mmio_base = crate::hardware::pci_memory_bar(device, 0)?;
        let mmio_end = mmio_base
            .checked_add(MMIO_WINDOW_SIZE)
            .ok_or("xHCI MMIO range overflows")?;
        crate::memory::map_mmio_range(mmio_base, mmio_end)?;

        let cap_length = read_u8(mmio_base, 0) as usize;
        let hcs_params1 = read_u32(mmio_base, 0x04);
        let hcc_params1 = read_u32(mmio_base, 0x10);
        if hcc_params1 & 1 == 0 {
            return Err("xHCI controller does not support 64-bit addressing");
        }
        let doorbell_offset = read_u32(mmio_base, 0x14);
        let runtime_offset = read_u32(mmio_base, 0x18);
        let offsets = decode_register_offsets(cap_length, doorbell_offset, runtime_offset)?;
        if offsets.doorbell + 4 > MMIO_WINDOW_SIZE as usize
            || offsets.runtime + 0x40 > MMIO_WINDOW_SIZE as usize
        {
            return Err("xHCI register offsets exceed the mapped MMIO window");
        }

        let operational = offsets.operational;
        let command = read_u32(mmio_base, operational);
        write_u32(mmio_base, operational, command & !USBCMD_RUN);
        wait_until(mmio_base, operational + 4, USBSTS_HALTED, true)?;

        write_u32(
            mmio_base,
            operational,
            read_u32(mmio_base, operational) | USBCMD_RESET,
        );
        wait_until(mmio_base, operational, USBCMD_RESET, false)?;
        wait_until(
            mmio_base,
            operational + 4,
            USBSTS_CONTROLLER_NOT_READY,
            false,
        )?;

        let dcbaa = DmaPage::allocate()?;
        let command_ring = DmaPage::allocate()?;
        let event_ring = DmaPage::allocate()?;
        let erst = DmaPage::allocate()?;
        initialize_command_ring(&command_ring);
        initialize_event_ring(&event_ring, &erst);

        write_u64(mmio_base, operational + 0x30, dcbaa.physical_address());
        write_u64(
            mmio_base,
            operational + 0x18,
            command_ring.physical_address() | 1,
        );

        let runtime = offsets.runtime;
        write_u32(mmio_base, runtime + 0x20, 0);
        write_u32(mmio_base, runtime + 0x28, 1);
        write_u64(mmio_base, runtime + 0x30, erst.physical_address());
        write_u64(mmio_base, runtime + 0x38, event_ring.physical_address());

        let max_slots = (hcs_params1 & 0xFF) as u8;
        write_u32(mmio_base, operational + 0x38, u32::from(max_slots));
        write_u32(
            mmio_base,
            operational,
            read_u32(mmio_base, operational) | USBCMD_RUN,
        );
        wait_until(mmio_base, operational + 4, USBSTS_HALTED, false)?;

        Ok(Self {
            _dcbaa: dcbaa,
            command_ring,
            event_ring,
            _erst: erst,
            event_index: 0,
            event_cycle: TRB_CYCLE,
            command_index: 0,
            doorbell_offset: offsets.doorbell,
            runtime_offset: offsets.runtime,
            mmio_base,
            operational_offset: operational,
            max_ports: (hcs_params1 >> 24) as u8,
            context_size: if hcc_params1 & (1 << 2) != 0 { 64 } else { 32 },
            devices: Vec::new(),
        })
    }

    fn connected_root_ports(&self) -> Vec<u8> {
        let mut connected = Vec::new();
        for port in 0..self.max_ports {
            let port_offset = self.operational_offset + 0x400 + usize::from(port) * 0x10;
            if read_u32(self.mmio_base, port_offset) & 1 != 0 {
                connected.push(port + 1);
            }
        }
        connected
    }

    fn enumerate_connected_devices(&mut self) {
        for root_port in self.connected_root_ports() {
            match self.enumerate_port(root_port) {
                Ok(device) => {
                    crate::serial_print!(
                        "USB: addressed device on root port {} (slot {}, speed ID {})\n",
                        device.root_port,
                        device.slot_id,
                        device.speed
                    );
                    self.devices.push(device);
                }
                Err(error) => {
                    crate::serial_print!(
                        "USB: could not enumerate root port {}: {}\n",
                        root_port,
                        error
                    );
                }
            }
        }
    }

    fn enumerate_port(&mut self, root_port: u8) -> Result<UsbDevice, &'static str> {
        let port_offset = self.operational_offset + 0x400 + usize::from(root_port - 1) * 0x10;
        write_u32(self.mmio_base, port_offset, PORTSC_RESET);
        wait_until(self.mmio_base, port_offset, PORTSC_RESET_CHANGE, true)?;
        let port_status = read_u32(self.mmio_base, port_offset);
        if port_status & PORTSC_CONNECTED == 0 {
            return Err("device disconnected during port reset");
        }
        let speed = ((port_status >> 10) & 0xF) as u8;
        write_u32(self.mmio_base, port_offset, PORTSC_RESET_CHANGE);

        let slot_id = self.enable_slot()?;
        let input_context = DmaPage::allocate()?;
        let output_context = DmaPage::allocate()?;
        let ep0_ring = DmaPage::allocate()?;
        let descriptor_buffer = DmaPage::allocate()?;
        initialize_command_ring(&ep0_ring);
        unsafe {
            write_dma_u64(
                &self._dcbaa,
                usize::from(slot_id) * 8,
                output_context.physical_address(),
            );
        }
        prepare_address_context(
            &input_context,
            &ep0_ring,
            self.context_size,
            root_port,
            speed,
            control_endpoint_packet_size(speed)?,
        );
        self.address_device(slot_id, &input_context)?;

        let mut device = UsbDevice {
            slot_id,
            root_port,
            speed,
            _input_context: input_context,
            _output_context: output_context,
            ep0_ring,
            descriptor_buffer,
            ep0_index: 0,
        };
        let descriptor = self.read_device_descriptor(&mut device)?;
        crate::serial_print!(
            "USB device descriptor: vendor {:04X}, product {:04X}, USB {:x}.{:02x}\n",
            u16::from_le_bytes([descriptor[8], descriptor[9]]),
            u16::from_le_bytes([descriptor[10], descriptor[11]]),
            descriptor[3],
            descriptor[2]
        );
        Ok(device)
    }

    fn enable_slot(&mut self) -> Result<u8, &'static str> {
        let command = self.submit_command(0, 0, TRB_TYPE_ENABLE_SLOT << TRB_TYPE_SHIFT)?;
        let event = self.wait_for_event(TRB_TYPE_COMMAND_COMPLETION)?;
        if event.completion_code != COMPLETION_SUCCESS || event.command_pointer != command {
            return Err("xHCI Enable Slot command failed");
        }
        if event.slot_id == 0 {
            return Err("xHCI returned an invalid slot ID");
        }
        Ok(event.slot_id)
    }

    fn address_device(
        &mut self,
        slot_id: u8,
        input_context: &DmaPage,
    ) -> Result<(), &'static str> {
        let command = self.submit_command(
            input_context.physical_address(),
            0,
            (TRB_TYPE_ADDRESS_DEVICE << TRB_TYPE_SHIFT) | (u32::from(slot_id) << 24),
        )?;
        let event = self.wait_for_event(TRB_TYPE_COMMAND_COMPLETION)?;
        if event.completion_code != COMPLETION_SUCCESS || event.command_pointer != command {
            return Err("xHCI Address Device command failed");
        }
        Ok(())
    }

    fn read_device_descriptor(&mut self, device: &mut UsbDevice) -> Result<[u8; 18], &'static str> {
        let setup = [0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x12, 0x00];
        let setup_parameter = u64::from_le_bytes(setup);
        let data_physical = device.descriptor_buffer.physical_address();
        let ring = &device.ep0_ring;
        let setup_index = device.ep0_index;
        write_trb(
            ring,
            setup_index,
            setup_parameter,
            8 | (3 << 16),
            (TRB_TYPE_SETUP_STAGE << TRB_TYPE_SHIFT)
                | TRB_IMMEDIATE_DATA
                | TRB_CHAIN
                | TRB_CYCLE,
        );
        write_trb(
            ring,
            setup_index + 1,
            data_physical,
            18,
            (TRB_TYPE_DATA_STAGE << TRB_TYPE_SHIFT)
                | (1 << 16)
                | TRB_CHAIN
                | TRB_CYCLE,
        );
        write_trb(
            ring,
            setup_index + 2,
            0,
            0,
            (TRB_TYPE_STATUS_STAGE << TRB_TYPE_SHIFT) | TRB_IOC | TRB_CYCLE,
        );
        device.ep0_index += 3;
        fence(Ordering::Release);
        write_u32(
            self.mmio_base,
            self.doorbell_offset + usize::from(device.slot_id) * 4,
            1,
        );

        let event = self.wait_for_event(TRB_TYPE_TRANSFER_EVENT)?;
        if event.completion_code != COMPLETION_SUCCESS
            || event.slot_id != device.slot_id
            || event.endpoint_id != 1
        {
            return Err("USB device-descriptor control transfer failed");
        }

        let mut descriptor = [0u8; 18];
        unsafe {
            ptr::copy_nonoverlapping(
                device.descriptor_buffer.virtual_address(),
                descriptor.as_mut_ptr(),
                descriptor.len(),
            );
        }
        if descriptor[0] < descriptor.len() as u8 || descriptor[1] != 1 {
            return Err("USB device returned a malformed device descriptor");
        }
        Ok(descriptor)
    }

    fn submit_command(
        &mut self,
        parameter: u64,
        status: u32,
        control: u32,
    ) -> Result<u64, &'static str> {
        if self.command_index >= TRBS_PER_SEGMENT as usize - 1 {
            return Err("xHCI command ring is full");
        }
        let index = self.command_index;
        write_trb(
            &self.command_ring,
            index,
            parameter,
            status,
            control | TRB_CYCLE,
        );
        self.command_index += 1;
        let command_pointer = self.command_ring.physical_address() + (index as u64) * 16;
        fence(Ordering::Release);
        write_u32(self.mmio_base, self.doorbell_offset, 0);
        Ok(command_pointer)
    }

    fn wait_for_event(&mut self, expected_type: u32) -> Result<XhciEvent, &'static str> {
        for _ in 0..10_000_000 {
            let event_pointer = self.event_ring.virtual_address().wrapping_add(self.event_index * 16);
            let control = unsafe { ptr::read_volatile(event_pointer.add(12) as *const u32) };
            if control & TRB_CYCLE != self.event_cycle {
                core::hint::spin_loop();
                continue;
            }

            let parameter_low = unsafe { ptr::read_volatile(event_pointer as *const u32) };
            let parameter_high = unsafe { ptr::read_volatile(event_pointer.add(4) as *const u32) };
            let status = unsafe { ptr::read_volatile(event_pointer.add(8) as *const u32) };
            self.event_index += 1;
            if self.event_index == TRBS_PER_SEGMENT as usize {
                self.event_index = 0;
                self.event_cycle ^= 1;
            }
            let dequeue = self.event_ring.physical_address()
                + (self.event_index as u64) * 16
                | (1 << 3);
            write_u64(self.mmio_base, self.runtime_offset + 0x38, dequeue);

            let event_type = (control >> TRB_TYPE_SHIFT) & 0x3F;
            if event_type == expected_type {
                return Ok(XhciEvent {
                    completion_code: (status >> 24) as u8,
                    command_pointer: (u64::from(parameter_high) << 32)
                        | u64::from(parameter_low),
                    endpoint_id: ((control >> 16) & 0x1F) as u8,
                    slot_id: (control >> 24) as u8,
                });
            }
        }
        Err("timed out waiting for an xHCI event")
    }
}

struct XhciEvent {
    completion_code: u8,
    command_pointer: u64,
    endpoint_id: u8,
    slot_id: u8,
}

struct RegisterOffsets {
    operational: usize,
    doorbell: usize,
    runtime: usize,
}

fn decode_register_offsets(
    cap_length: usize,
    doorbell_offset: u32,
    runtime_offset: u32,
) -> Result<RegisterOffsets, &'static str> {
    let doorbell = (doorbell_offset & !0x3) as usize;
    let runtime = (runtime_offset & !0x1F) as usize;
    if cap_length < 0x20
        || cap_length % 4 != 0
        || doorbell == 0
        || runtime == 0
        || doorbell % 4 != 0
        || runtime % 4 != 0
    {
        return Err("xHCI capability registers contain invalid offsets");
    }
    Ok(RegisterOffsets {
        operational: cap_length,
        doorbell,
        runtime,
    })
}

fn initialize_command_ring(ring: &DmaPage) {
    unsafe {
        let link = ring
            .virtual_address()
            .add((TRBS_PER_SEGMENT as usize - 1) * 16);
        ptr::write_volatile(link as *mut u32, ring.physical_address() as u32);
        ptr::write_volatile(
            link.add(4) as *mut u32,
            (ring.physical_address() >> 32) as u32,
        );
        ptr::write_volatile(link.add(8) as *mut u32, 6 << 10 | 1 << 1 | 1);
        ptr::write_volatile(link.add(12) as *mut u32, 0);
    }
}

fn initialize_event_ring(event_ring: &DmaPage, erst: &DmaPage) {
    unsafe {
        let entry = erst.virtual_address();
        ptr::write_volatile(entry as *mut u32, event_ring.physical_address() as u32);
        ptr::write_volatile(
            entry.add(4) as *mut u32,
            (event_ring.physical_address() >> 32) as u32,
        );
        ptr::write_volatile(entry.add(8) as *mut u32, TRBS_PER_SEGMENT);
        ptr::write_volatile(entry.add(12) as *mut u32, 0);
    }
}

fn control_endpoint_packet_size(speed: u8) -> Result<u16, &'static str> {
    match speed {
        1 | 2 => Ok(8),
        3 => Ok(64),
        4 => Ok(512),
        _ => Err("USB port reports an unsupported speed ID"),
    }
}

fn prepare_address_context(
    input: &DmaPage,
    ep0_ring: &DmaPage,
    context_size: usize,
    root_port: u8,
    speed: u8,
    max_packet_size: u16,
) {
    unsafe {
        let context = input.virtual_address();
        write_dma_u32(input, 4, 0b11);

        let slot_context = context.add(context_size);
        ptr::write_volatile(
            slot_context as *mut u32,
            (u32::from(speed) << 20) | (1 << 27),
        );
        ptr::write_volatile(
            slot_context.add(4) as *mut u32,
            u32::from(root_port) << 16,
        );

        let ep0_context = context.add(context_size * 2);
        ptr::write_volatile(
            ep0_context.add(4) as *mut u32,
            (3 << 1) | (4 << 3) | (u32::from(max_packet_size) << 16),
        );
        ptr::write_volatile(
            ep0_context.add(8) as *mut u32,
            ep0_ring.physical_address() as u32 | TRB_CYCLE,
        );
        ptr::write_volatile(
            ep0_context.add(12) as *mut u32,
            (ep0_ring.physical_address() >> 32) as u32,
        );
        ptr::write_volatile(ep0_context.add(16) as *mut u32, 8);
    }
}

fn write_dma_u32(page: &DmaPage, offset: usize, value: u32) {
    unsafe {
        ptr::write_volatile(page.virtual_address().add(offset) as *mut u32, value);
    }
}

fn write_dma_u64(page: &DmaPage, offset: usize, value: u64) {
    unsafe {
        ptr::write_volatile(page.virtual_address().add(offset) as *mut u64, value);
    }
}

fn write_trb(page: &DmaPage, index: usize, parameter: u64, status: u32, control: u32) {
    let trb = page.virtual_address().wrapping_add(index * 16);
    unsafe {
        ptr::write_volatile(trb as *mut u32, parameter as u32);
        ptr::write_volatile(trb.add(4) as *mut u32, (parameter >> 32) as u32);
        ptr::write_volatile(trb.add(8) as *mut u32, status);
        ptr::write_volatile(trb.add(12) as *mut u32, control);
    }
}

fn wait_until(base: u64, offset: usize, mask: u32, set: bool) -> Result<(), &'static str> {
    for _ in 0..1_000_000 {
        let is_set = read_u32(base, offset) & mask != 0;
        if is_set == set {
            return Ok(());
        }
        core::hint::spin_loop();
    }
    Err("xHCI register timed out")
}

fn read_u8(base: u64, offset: usize) -> u8 {
    unsafe { ptr::read_volatile((base as usize + offset) as *const u8) }
}

fn read_u32(base: u64, offset: usize) -> u32 {
    unsafe { ptr::read_volatile((base as usize + offset) as *const u32) }
}

fn write_u32(base: u64, offset: usize, value: u32) {
    unsafe {
        ptr::write_volatile((base as usize + offset) as *mut u32, value);
    }
}

fn write_u64(base: u64, offset: usize, value: u64) {
    unsafe {
        ptr::write_volatile((base as usize + offset) as *mut u64, value);
    }
}

#[cfg(test)]
mod tests {
    use super::decode_register_offsets;

    #[test]
    fn decodes_xhci_register_offsets_and_masks_reserved_bits() {
        let offsets = decode_register_offsets(0x40, 0x1003, 0x2007).unwrap();
        assert_eq!(offsets.operational, 0x40);
        assert_eq!(offsets.doorbell, 0x1000);
        assert_eq!(offsets.runtime, 0x2000);
    }

    #[test]
    fn rejects_invalid_capability_length_and_missing_register_windows() {
        assert!(decode_register_offsets(0x1C, 0x1000, 0x2000).is_err());
        assert!(decode_register_offsets(0x42, 0x1000, 0x2000).is_err());
        assert!(decode_register_offsets(0x40, 0, 0x2000).is_err());
        assert!(decode_register_offsets(0x40, 0x1000, 0).is_err());
    }
}
