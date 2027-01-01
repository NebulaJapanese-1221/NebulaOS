use alloc::vec::Vec;
use core::ptr;
use core::sync::atomic::{fence, AtomicU32, Ordering};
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
const PORTSC_CONNECT_CHANGE: u32 = 1 << 17;
const PORTSC_RESET: u32 = 1 << 4;
const PORTSC_RESET_CHANGE: u32 = 1 << 21;
const TRB_CYCLE: u32 = 1;
const TRB_CHAIN: u32 = 1 << 4;
const TRB_IOC: u32 = 1 << 5;
const TRB_IMMEDIATE_DATA: u32 = 1 << 6;
const TRB_TYPE_SHIFT: u32 = 10;
const TRB_TYPE_LINK: u32 = 6;
const TRB_TYPE_ENABLE_SLOT: u32 = 9;
const TRB_TYPE_DISABLE_SLOT: u32 = 10;
const TRB_TYPE_ADDRESS_DEVICE: u32 = 11;
const TRB_TYPE_SETUP_STAGE: u32 = 2;
const TRB_TYPE_DATA_STAGE: u32 = 3;
const TRB_TYPE_STATUS_STAGE: u32 = 4;
const TRB_TYPE_COMMAND_COMPLETION: u32 = 33;
const TRB_TYPE_TRANSFER_EVENT: u32 = 32;
const COMPLETION_SUCCESS: u8 = 1;
const COMPLETION_SHORT_PACKET: u8 = 13;

static CONTROLLER: Mutex<Option<XhciController>> = Mutex::new(None);
static NEXT_BOT_TAG: AtomicU32 = AtomicU32::new(1);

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
    input_context: DmaPage,
    _output_context: DmaPage,
    ep0_ring: DmaPage,
    descriptor_buffer: DmaPage,
    ep0_index: usize,
    configuration_value: u8,
    interfaces: Vec<UsbInterface>,
    active_endpoints: Vec<ActiveEndpoint>,
    mass_storage: Option<UsbMassStorageInfo>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UsbMassStorageInfo {
    pub slot_id: u8,
    pub root_port: u8,
    pub block_count: u32,
    pub block_size: u32,
}

struct UsbInterface {
    number: u8,
    alternate_setting: u8,
    class: u8,
    subclass: u8,
    protocol: u8,
    endpoints: Vec<UsbEndpoint>,
}

#[derive(Clone, Copy)]
struct UsbEndpoint {
    address: u8,
    attributes: u8,
    max_packet_size: u16,
    interval: u8,
}

struct ActiveEndpoint {
    endpoint_id: u8,
    speed: u8,
    interface_number: u8,
    class: u8,
    protocol: u8,
    descriptor: UsbEndpoint,
    ring: DmaPage,
    report_buffer: DmaPage,
    producer_index: usize,
    producer_cycle: u32,
    transfer_queued: bool,
}

struct ParsedConfiguration {
    configuration_value: u8,
    interfaces: Vec<UsbInterface>,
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

pub fn poll_input() {
    let mut controller = CONTROLLER.lock();
    if let Some(controller) = controller.as_mut() {
        controller.poll_hid_reports();
    }
}

pub fn mass_storage_devices() -> Vec<UsbMassStorageInfo> {
    CONTROLLER
        .lock()
        .as_ref()
        .map(|controller| {
            controller
                .devices
                .iter()
                .filter_map(|device| device.mass_storage)
                .collect()
        })
        .unwrap_or_default()
}

pub fn read_mass_storage_sector(
    slot_id: u8,
    lba: u32,
    output: &mut [u8; 512],
) -> Result<(), &'static str> {
    let mut controller = CONTROLLER.lock();
    let controller = controller
        .as_mut()
        .ok_or("xHCI controller is not initialized")?;
    let device_index = controller
        .devices
        .iter()
        .position(|device| device.slot_id == slot_id)
        .ok_or("USB mass-storage device was not found")?;
    let info = controller.devices[device_index]
        .mass_storage
        .ok_or("USB device is not a usable mass-storage device")?;
    if info.block_size != 512 || lba >= info.block_count {
        return Err("USB mass-storage sector is outside the supported range");
    }

    let lba_bytes = lba.to_be_bytes();
    let command = [
        0x28,
        0,
        lba_bytes[0],
        lba_bytes[1],
        lba_bytes[2],
        lba_bytes[3],
        0,
        0,
        1,
        0,
    ];
    let data = controller.scsi_command_by_index(device_index, &command, 512, None)?;
    if data.len() != output.len() {
        return Err("USB mass-storage read returned a short sector");
    }
    output.copy_from_slice(&data);
    Ok(())
}

pub fn write_mass_storage_sector(
    slot_id: u8,
    lba: u32,
    input: &[u8; 512],
) -> Result<(), &'static str> {
    let mut controller = CONTROLLER.lock();
    let controller = controller
        .as_mut()
        .ok_or("xHCI controller is not initialized")?;
    let device_index = controller
        .devices
        .iter()
        .position(|device| device.slot_id == slot_id)
        .ok_or("USB mass-storage device was not found")?;
    let info = controller.devices[device_index]
        .mass_storage
        .ok_or("USB device is not a usable mass-storage device")?;
    if info.block_size != 512 || lba >= info.block_count {
        return Err("USB mass-storage sector is outside the supported range");
    }

    let lba_bytes = lba.to_be_bytes();
    let command = [
        0x2A,
        0,
        lba_bytes[0],
        lba_bytes[1],
        lba_bytes[2],
        lba_bytes[3],
        0,
        0,
        1,
        0,
    ];
    controller.scsi_command_by_index(device_index, &command, 512, Some(input))?;
    Ok(())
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
        for device_index in 0..self.devices.len() {
            for endpoint_index in 0..self.devices[device_index].active_endpoints.len() {
                if self.devices[device_index].active_endpoints[endpoint_index].class == 3 {
                    if let Err(error) = self.queue_interrupt_report(device_index, endpoint_index) {
                        crate::serial_print!("USB HID endpoint setup failed: {}\n", error);
                    }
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
            input_context,
            _output_context: output_context,
            ep0_ring,
            descriptor_buffer,
            ep0_index: 0,
            configuration_value: 0,
            interfaces: Vec::new(),
            active_endpoints: Vec::new(),
            mass_storage: None,
        };
        let descriptor = self.control_in(&mut device, 0x80, 6, 0x0100, 0, 18)?;
        if descriptor.len() < 18 || descriptor[0] < 18 || descriptor[1] != 1 {
            return Err("USB device returned a malformed device descriptor");
        }
        crate::serial_print!(
            "USB device descriptor: vendor {:04X}, product {:04X}, USB {:x}.{:02x}\n",
            u16::from_le_bytes([descriptor[8], descriptor[9]]),
            u16::from_le_bytes([descriptor[10], descriptor[11]]),
            descriptor[3],
            descriptor[2]
        );
        let configuration_header = self.control_in(&mut device, 0x80, 6, 0x0200, 0, 9)?;
        if configuration_header.len() < 9 || configuration_header[1] != 2 {
            return Err("USB device returned a malformed configuration header");
        }
        let total_length = usize::from(u16::from_le_bytes([
            configuration_header[2],
            configuration_header[3],
        ]));
        if !(9..=4096).contains(&total_length) {
            return Err("USB configuration descriptor exceeds the supported size");
        }
        let configuration = self.control_in(&mut device, 0x80, 6, 0x0200, 0, total_length)?;
        let parsed = parse_configuration(&configuration)?;
        if parsed.configuration_value == 0 {
            return Err("USB configuration has an invalid configuration value");
        }
        self.set_configuration(&mut device, parsed.configuration_value)?;
        device.configuration_value = parsed.configuration_value;
        device.interfaces = parsed.interfaces;
        for index in 0..device.interfaces.len() {
            let interface = &device.interfaces[index];
            let number = interface.number;
            let class = interface.class;
            let subclass = interface.subclass;
            let protocol = interface.protocol;
            let endpoint_count = interface.endpoints.len();
            crate::serial_print!(
                "USB interface {} class {:02X}/{:02X}/{:02X}, {} endpoints\n",
                number,
                class,
                subclass,
                protocol,
                endpoint_count
            );
            if class == 3 && subclass == 1 && matches!(protocol, 1 | 2) {
                self.control_no_data(&mut device, 0x21, 11, 0, u16::from(number))?;
                crate::serial_print!(
                    "USB boot HID interface {} selected (protocol {})\n",
                    number,
                    protocol
                );
            } else if class == 8 && subclass == 6 && protocol == 0x50 {
                crate::serial_print!("USB bulk-only mass-storage interface {} detected\n", number);
            }
        }
        self.configure_device_endpoints(&mut device)?;
        if device.interfaces.iter().any(|interface| {
            interface.class == 8 && interface.subclass == 6 && interface.protocol == 0x50
        }) {
            if let Err(error) = self.initialize_mass_storage(&mut device) {
                crate::serial_print!("USB mass-storage initialization failed: {}\n", error);
            }
        }
        Ok(device)
    }

    fn configure_device_endpoints(&mut self, device: &mut UsbDevice) -> Result<(), &'static str> {
        let mut selected = Vec::new();
        for interface in &device.interfaces {
            let is_boot_hid = interface.class == 3
                && interface.subclass == 1
                && matches!(interface.protocol, 1 | 2);
            let is_mass_storage =
                interface.class == 8 && interface.subclass == 6 && interface.protocol == 0x50;
            if interface.alternate_setting != 0 || (!is_boot_hid && !is_mass_storage) {
                continue;
            }
            for endpoint in &interface.endpoints {
                let transfer_type = endpoint.attributes & 0x03;
                let direction_in = endpoint.address & 0x80 != 0;
                if (is_boot_hid && transfer_type == 3 && direction_in)
                    || (is_mass_storage && transfer_type == 2)
                {
                    selected.push((
                        interface.number,
                        interface.class,
                        interface.protocol,
                        *endpoint,
                    ));
                }
            }
        }
        if selected.is_empty() {
            return Ok(());
        }

        let mut active = Vec::new();
        let mut context_entries = 1u8;
        let mut add_flags = 1u32;
        for (interface_number, class, protocol, descriptor) in selected {
            let endpoint_number = descriptor.address & 0x0F;
            if endpoint_number == 0 {
                continue;
            }
            let endpoint_id = endpoint_number * 2 + u8::from(descriptor.address & 0x80 != 0);
            context_entries = context_entries.max(endpoint_id);
            add_flags |= 1u32 << endpoint_id;
            active.push(ActiveEndpoint {
                endpoint_id,
                speed: device.speed,
                interface_number,
                class,
                protocol,
                descriptor,
                ring: DmaPage::allocate()?,
                report_buffer: DmaPage::allocate()?,
                producer_index: 0,
                producer_cycle: TRB_CYCLE,
                transfer_queued: false,
            });
        }
        if active.is_empty() {
            return Ok(());
        }

        unsafe {
            ptr::write_bytes(device.input_context.virtual_address(), 0, 4096);
        }
        write_dma_u32(&device.input_context, 4, add_flags);
        let slot_context = self.context_size;
        write_dma_u32(
            &device.input_context,
            slot_context,
            (u32::from(device.speed) << 20) | (u32::from(context_entries) << 27),
        );
        write_dma_u32(
            &device.input_context,
            slot_context + 4,
            u32::from(device.root_port) << 16,
        );
        for endpoint in &active {
            initialize_command_ring(&endpoint.ring);
            prepare_endpoint_context(&device.input_context, self.context_size, endpoint)?;
        }

        let command = self.submit_command(
            device.input_context.physical_address(),
            0,
            (12 << TRB_TYPE_SHIFT) | (u32::from(device.slot_id) << 24),
        )?;
        let event = self.wait_for_event(TRB_TYPE_COMMAND_COMPLETION)?;
        if event.completion_code != COMPLETION_SUCCESS || event.command_pointer != command {
            return Err("xHCI Configure Endpoint command failed");
        }
        device.active_endpoints = active;
        Ok(())
    }

    fn initialize_mass_storage(&mut self, device: &mut UsbDevice) -> Result<(), &'static str> {
        let interface_number = device
            .interfaces
            .iter()
            .find(|interface| {
                interface.class == 8 && interface.subclass == 6 && interface.protocol == 0x50
            })
            .map(|interface| interface.number)
            .ok_or("USB bulk-only mass-storage interface is missing")?;

        self.control_no_data(device, 0x21, 0xFF, 0, u16::from(interface_number))?;
        let max_lun = self.control_in(device, 0xA1, 0xFE, 0, u16::from(interface_number), 1)?;
        let max_lun = max_lun
            .first()
            .copied()
            .ok_or("USB mass-storage GET MAX LUN returned no data")?;
        if max_lun != 0 {
            return Err("USB mass-storage devices with multiple LUNs are not supported");
        }

        let inquiry = self.scsi_command(device, &[0x12, 0, 0, 0, 36, 0], 36, None)?;
        if inquiry.len() < 36 {
            return Err("USB mass-storage INQUIRY returned a short response");
        }
        let capacity = self.scsi_command(device, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8, None)?;
        if capacity.len() != 8 {
            return Err("USB mass-storage READ CAPACITY returned a short response");
        }
        let last_lba = u32::from_be_bytes(capacity[0..4].try_into().unwrap());
        let block_count = last_lba
            .checked_add(1)
            .ok_or("USB mass-storage capacity exceeds 32-bit LBA support")?;
        let block_size = u32::from_be_bytes(capacity[4..8].try_into().unwrap());
        if block_count == 0 || block_size == 0 {
            return Err("USB mass-storage device reported invalid capacity");
        }
        device.mass_storage = Some(UsbMassStorageInfo {
            slot_id: device.slot_id,
            root_port: device.root_port,
            block_count,
            block_size,
        });
        crate::serial_print!(
            "USB mass storage: {} blocks of {} bytes\n",
            block_count,
            block_size
        );
        Ok(())
    }

    fn scsi_command_by_index(
        &mut self,
        device_index: usize,
        command: &[u8],
        transfer_length: u32,
        data_out: Option<&[u8]>,
    ) -> Result<Vec<u8>, &'static str> {
        let mut device = self.devices.swap_remove(device_index);
        let result = self.scsi_command(&mut device, command, transfer_length, data_out);
        self.devices.push(device);
        result
    }

    fn scsi_command(
        &mut self,
        device: &mut UsbDevice,
        command: &[u8],
        transfer_length: u32,
        data_out: Option<&[u8]>,
    ) -> Result<Vec<u8>, &'static str> {
        if command.is_empty() || command.len() > 16 {
            return Err("SCSI command length is unsupported");
        }
        let mut bulk_in = None;
        let mut bulk_out = None;
        for endpoint in &device.active_endpoints {
            if endpoint.class != 8 || endpoint.descriptor.attributes & 0x03 != 2 {
                continue;
            }
            if endpoint.descriptor.address & 0x80 != 0 {
                bulk_in = Some(endpoint.endpoint_id);
            } else {
                bulk_out = Some(endpoint.endpoint_id);
            }
        }
        let bulk_in = bulk_in.ok_or("USB mass-storage bulk IN endpoint is missing")?;
        let bulk_out = bulk_out.ok_or("USB mass-storage bulk OUT endpoint is missing")?;
        let tag = NEXT_BOT_TAG.fetch_add(1, Ordering::Relaxed);

        let mut cbw = [0u8; 31];
        cbw[0..4].copy_from_slice(&0x4342_5355u32.to_le_bytes());
        cbw[4..8].copy_from_slice(&tag.to_le_bytes());
        cbw[8..12].copy_from_slice(&transfer_length.to_le_bytes());
        cbw[12] = if transfer_length == 0 {
            0
        } else if data_out.is_some() {
            0
        } else {
            0x80
        };
        cbw[13] = 0;
        cbw[14] = command.len() as u8;
        cbw[15..15 + command.len()].copy_from_slice(command);
        self.bulk_transfer(device, bulk_out, Some(&cbw), cbw.len())?;

        let data = if transfer_length == 0 {
            Vec::new()
        } else if let Some(data) = data_out {
            if data.len() != transfer_length as usize {
                return Err("SCSI output payload does not match the command transfer length");
            }
            self.bulk_transfer(device, bulk_out, Some(data), data.len())?;
            Vec::new()
        } else {
            self.bulk_transfer(device, bulk_in, None, transfer_length as usize)?
        };

        let status = self.bulk_transfer(device, bulk_in, None, 13)?;
        if status.len() != 13
            || u32::from_le_bytes(status[0..4].try_into().unwrap()) != 0x5342_5355
            || u32::from_le_bytes(status[4..8].try_into().unwrap()) != tag
            || status[12] != 0
        {
            return Err("USB mass-storage command status reported failure");
        }
        Ok(data)
    }

    fn bulk_transfer(
        &mut self,
        device: &mut UsbDevice,
        endpoint_id: u8,
        output: Option<&[u8]>,
        length: usize,
    ) -> Result<Vec<u8>, &'static str> {
        if length == 0 || length > 4096 || output.is_some_and(|bytes| bytes.len() != length) {
            return Err("USB bulk transfer length is unsupported");
        }
        let slot_id = device.slot_id;
        {
            let endpoint = device
                .active_endpoints
                .iter_mut()
                .find(|endpoint| endpoint.endpoint_id == endpoint_id)
                .ok_or("USB bulk endpoint was not configured")?;
            if endpoint.descriptor.attributes & 0x03 != 2 {
                return Err("USB endpoint is not a bulk endpoint");
            }
            if endpoint.producer_index >= TRBS_PER_SEGMENT as usize - 1 {
                let link = endpoint
                    .ring
                    .virtual_address()
                    .wrapping_add((TRBS_PER_SEGMENT as usize - 1) * 16);
                unsafe {
                    ptr::write_volatile(
                        link.add(12) as *mut u32,
                        (TRB_TYPE_LINK << TRB_TYPE_SHIFT) | (1 << 1) | endpoint.producer_cycle,
                    );
                }
                endpoint.producer_index = 0;
                endpoint.producer_cycle ^= 1;
            }

            let buffer = endpoint.report_buffer.virtual_address();
            unsafe {
                ptr::write_bytes(buffer, 0, 4096);
                if let Some(output) = output {
                    ptr::copy_nonoverlapping(output.as_ptr(), buffer, length);
                }
            }
            let index = endpoint.producer_index;
            write_trb(
                &endpoint.ring,
                index,
                endpoint.report_buffer.physical_address(),
                length as u32,
                (1 << TRB_TYPE_SHIFT) | TRB_IOC | endpoint.producer_cycle,
            );
            endpoint.producer_index += 1;
        }
        fence(Ordering::Release);
        write_u32(
            self.mmio_base,
            self.doorbell_offset + usize::from(slot_id) * 4,
            u32::from(endpoint_id),
        );
        let event = self.wait_for_transfer_event(slot_id, endpoint_id)?;
        if event.completion_code != COMPLETION_SUCCESS {
            return Err("USB bulk transfer failed");
        }
        let actual_length = length.saturating_sub(event.residual as usize);
        if output.is_some() && actual_length != length {
            return Err("USB bulk OUT transfer was short");
        }
        let endpoint = device
            .active_endpoints
            .iter()
            .find(|endpoint| endpoint.endpoint_id == endpoint_id)
            .ok_or("USB bulk endpoint disappeared")?;
        let mut data = alloc::vec![0; actual_length];
        if output.is_none() {
            unsafe {
                ptr::copy_nonoverlapping(
                    endpoint.report_buffer.virtual_address(),
                    data.as_mut_ptr(),
                    actual_length,
                );
            }
        }
        Ok(data)
    }

    fn queue_interrupt_report(
        &mut self,
        device_index: usize,
        endpoint_index: usize,
    ) -> Result<(), &'static str> {
        let device = self
            .devices
            .get_mut(device_index)
            .ok_or("USB device index is invalid")?;
        let endpoint = device
            .active_endpoints
            .get_mut(endpoint_index)
            .ok_or("USB endpoint index is invalid")?;
        if endpoint.transfer_queued || endpoint.descriptor.attributes & 0x03 != 3 {
            return Ok(());
        }
        if endpoint.producer_index >= TRBS_PER_SEGMENT as usize - 1 {
            let link = endpoint
                .ring
                .virtual_address()
                .wrapping_add((TRBS_PER_SEGMENT as usize - 1) * 16);
            unsafe {
                ptr::write_volatile(
                    link.add(12) as *mut u32,
                    (TRB_TYPE_LINK << TRB_TYPE_SHIFT) | (1 << 1) | endpoint.producer_cycle,
                );
            }
            endpoint.producer_index = 0;
            endpoint.producer_cycle ^= 1;
        }
        unsafe {
            ptr::write_bytes(endpoint.report_buffer.virtual_address(), 0, 4096);
        }
        write_trb(
            &endpoint.ring,
            endpoint.producer_index,
            endpoint.report_buffer.physical_address(),
            u32::from(endpoint.descriptor.max_packet_size),
            (1 << TRB_TYPE_SHIFT) | TRB_IOC | endpoint.producer_cycle,
        );
        endpoint.producer_index += 1;
        endpoint.transfer_queued = true;
        let endpoint_id = endpoint.endpoint_id;
        let slot_id = device.slot_id;
        fence(Ordering::Release);
        write_u32(
            self.mmio_base,
            self.doorbell_offset + usize::from(slot_id) * 4,
            u32::from(endpoint_id),
        );
        Ok(())
    }

    fn poll_hid_reports(&mut self) {
        while let Some(event) = self.pop_event() {
            self.process_transfer_event(event);
        }
        self.poll_root_ports();
    }

    fn poll_root_ports(&mut self) {
        for port_index in 0..self.max_ports {
            let root_port = port_index + 1;
            let port_offset = self.operational_offset + 0x400 + usize::from(port_index) * 0x10;
            let port_status = read_u32(self.mmio_base, port_offset);
            if port_status & PORTSC_CONNECT_CHANGE != 0 {
                write_u32(self.mmio_base, port_offset, PORTSC_CONNECT_CHANGE);
            } else {
                continue;
            }

            let device_index = self
                .devices
                .iter()
                .position(|device| device.root_port == root_port);
            if port_status & PORTSC_CONNECTED != 0 && device_index.is_none() {
                match self.enumerate_port(root_port) {
                    Ok(device) => {
                        crate::serial_print!(
                            "USB: hot-plugged device on root port {} (slot {}, speed ID {})\n",
                            device.root_port,
                            device.slot_id,
                            device.speed
                        );
                        self.devices.push(device);
                        let device_index = self.devices.len() - 1;
                        for endpoint_index in 0..self.devices[device_index].active_endpoints.len() {
                            if self.devices[device_index].active_endpoints[endpoint_index].class
                                == 3
                            {
                                if let Err(error) =
                                    self.queue_interrupt_report(device_index, endpoint_index)
                                {
                                    crate::serial_print!(
                                        "USB HID endpoint setup failed: {}\n",
                                        error
                                    );
                                }
                            }
                        }
                    }
                    Err(error) => {
                        crate::serial_print!(
                            "USB: hot-plug enumeration failed on root port {}: {}\n",
                            root_port,
                            error
                        );
                    }
                }
            } else if port_status & PORTSC_CONNECTED == 0 {
                if let Some(device_index) = device_index {
                    let slot_id = self.devices[device_index].slot_id;
                    match self.disable_device_slot(slot_id) {
                        Ok(()) => {
                            unsafe {
                                write_dma_u64(&self._dcbaa, usize::from(slot_id) * 8, 0);
                            }
                            self.devices.remove(device_index);
                            crate::serial_print!(
                                "USB: device disconnected from root port {}\n",
                                root_port
                            );
                        }
                        Err(error) => {
                            crate::serial_print!(
                                "USB: failed to disable disconnected slot {}: {}\n",
                                slot_id,
                                error
                            );
                        }
                    }
                }
            }
        }
    }

    fn disable_device_slot(&mut self, slot_id: u8) -> Result<(), &'static str> {
        let command = self.submit_command(
            0,
            0,
            (TRB_TYPE_DISABLE_SLOT << TRB_TYPE_SHIFT) | (u32::from(slot_id) << 24),
        )?;
        let event = self.wait_for_event(TRB_TYPE_COMMAND_COMPLETION)?;
        if event.completion_code != COMPLETION_SUCCESS || event.command_pointer != command {
            return Err("xHCI Disable Slot command failed");
        }
        Ok(())
    }

    fn process_transfer_event(&mut self, event: XhciEvent) {
        if event.event_type != TRB_TYPE_TRANSFER_EVENT {
            return;
        }
        let mut matching_endpoint = None;
        for (device_index, device) in self.devices.iter().enumerate() {
            if device.slot_id != event.slot_id {
                continue;
            }
            if let Some(endpoint_index) = device
                .active_endpoints
                .iter()
                .position(|endpoint| endpoint.endpoint_id == event.endpoint_id)
            {
                matching_endpoint = Some((device_index, endpoint_index));
            }
            break;
        }
        let Some((device_index, endpoint_index)) = matching_endpoint else {
            return;
        };
        let report = {
            let endpoint = &mut self.devices[device_index].active_endpoints[endpoint_index];
            endpoint.transfer_queued = false;
            if event.completion_code != COMPLETION_SUCCESS
                && event.completion_code != COMPLETION_SHORT_PACKET
            {
                crate::serial_print!(
                    "USB endpoint {} transfer failed with code {}\n",
                    endpoint.endpoint_id,
                    event.completion_code
                );
                return;
            }
            let size = usize::from(endpoint.descriptor.max_packet_size).min(64);
            let actual = size.saturating_sub(event.residual as usize);
            let mut report = alloc::vec![0; actual];
            unsafe {
                ptr::copy_nonoverlapping(
                    endpoint.report_buffer.virtual_address(),
                    report.as_mut_ptr(),
                    actual,
                );
            }
            (endpoint.class, endpoint.protocol, report)
        };
        if report.0 == 3 {
            if report.2.len() >= 3 && report.1 == 2 {
                crate::mouse::handle_usb_boot_report(&report.2);
            } else if report.2.len() >= 8 && report.1 == 1 {
                crate::keyboard::handle_usb_boot_report(&report.2);
            }
        }
        if let Err(error) = self.queue_interrupt_report(device_index, endpoint_index) {
            crate::serial_print!("USB HID report resubmit failed: {}\n", error);
        }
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

    fn address_device(&mut self, slot_id: u8, input_context: &DmaPage) -> Result<(), &'static str> {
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

    fn control_in(
        &mut self,
        device: &mut UsbDevice,
        request_type: u8,
        request: u8,
        value: u16,
        index: u16,
        length: usize,
    ) -> Result<Vec<u8>, &'static str> {
        if length == 0 || length > 4096 || length > u16::MAX as usize {
            return Err("USB control transfer length is unsupported");
        }
        let setup = setup_packet(request_type, request, value, index, length as u16);
        let data_physical = device.descriptor_buffer.physical_address();
        let ring = &device.ep0_ring;
        let setup_index = device.ep0_index;
        write_trb(
            ring,
            setup_index,
            u64::from_le_bytes(setup),
            8,
            (TRB_TYPE_SETUP_STAGE << TRB_TYPE_SHIFT)
                | TRB_IMMEDIATE_DATA
                | TRB_CHAIN
                | (3 << 16)
                | TRB_CYCLE,
        );
        write_trb(
            ring,
            setup_index + 1,
            data_physical,
            length as u32,
            (TRB_TYPE_DATA_STAGE << TRB_TYPE_SHIFT) | (1 << 16) | TRB_CHAIN | TRB_CYCLE,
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
            return Err("USB control read transfer failed");
        }

        let mut data = alloc::vec![0; length];
        unsafe {
            ptr::copy_nonoverlapping(
                device.descriptor_buffer.virtual_address(),
                data.as_mut_ptr(),
                length,
            );
        }
        Ok(data)
    }

    fn set_configuration(
        &mut self,
        device: &mut UsbDevice,
        configuration_value: u8,
    ) -> Result<(), &'static str> {
        self.control_no_data(device, 0, 9, u16::from(configuration_value), 0)
    }

    fn control_no_data(
        &mut self,
        device: &mut UsbDevice,
        request_type: u8,
        request: u8,
        value: u16,
        index: u16,
    ) -> Result<(), &'static str> {
        let setup = setup_packet(request_type, request, value, index, 0);
        let setup_index = device.ep0_index;
        let status_direction = if request_type & 0x80 == 0 { 1 << 16 } else { 0 };
        write_trb(
            &device.ep0_ring,
            setup_index,
            u64::from_le_bytes(setup),
            8,
            (TRB_TYPE_SETUP_STAGE << TRB_TYPE_SHIFT) | TRB_IMMEDIATE_DATA | TRB_CHAIN | TRB_CYCLE,
        );
        write_trb(
            &device.ep0_ring,
            setup_index + 1,
            0,
            0,
            (TRB_TYPE_STATUS_STAGE << TRB_TYPE_SHIFT) | status_direction | TRB_IOC | TRB_CYCLE,
        );
        device.ep0_index += 2;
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
            return Err("USB no-data control request failed");
        }
        Ok(())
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
            if let Some(event) = self.pop_event() {
                if event.event_type == expected_type {
                    return Ok(event);
                }
            } else {
                core::hint::spin_loop();
            }
        }
        Err("timed out waiting for an xHCI event")
    }

    fn wait_for_transfer_event(
        &mut self,
        slot_id: u8,
        endpoint_id: u8,
    ) -> Result<XhciEvent, &'static str> {
        for _ in 0..10_000_000 {
            if let Some(event) = self.pop_event() {
                if event.event_type == TRB_TYPE_TRANSFER_EVENT
                    && event.slot_id == slot_id
                    && event.endpoint_id == endpoint_id
                {
                    return Ok(event);
                }
                self.process_transfer_event(event);
            } else {
                core::hint::spin_loop();
            }
        }
        Err("timed out waiting for an xHCI transfer event")
    }

    fn pop_event(&mut self) -> Option<XhciEvent> {
        let event_pointer = self
            .event_ring
            .virtual_address()
            .wrapping_add(self.event_index * 16);
        let control = unsafe { ptr::read_volatile(event_pointer.add(12) as *const u32) };
        if control & TRB_CYCLE != self.event_cycle {
            return None;
        }

        let parameter_low = unsafe { ptr::read_volatile(event_pointer as *const u32) };
        let parameter_high = unsafe { ptr::read_volatile(event_pointer.add(4) as *const u32) };
        let status = unsafe { ptr::read_volatile(event_pointer.add(8) as *const u32) };
        self.event_index += 1;
        if self.event_index == TRBS_PER_SEGMENT as usize {
            self.event_index = 0;
            self.event_cycle ^= 1;
        }
        let dequeue =
            self.event_ring.physical_address() + (self.event_index as u64) * 16 | (1 << 3);
        write_u64(self.mmio_base, self.runtime_offset + 0x38, dequeue);

        Some(XhciEvent {
            event_type: (control >> TRB_TYPE_SHIFT) & 0x3F,
            completion_code: (status >> 24) as u8,
            residual: status & 0x00FF_FFFF,
            command_pointer: (u64::from(parameter_high) << 32) | u64::from(parameter_low),
            endpoint_id: ((control >> 16) & 0x1F) as u8,
            slot_id: (control >> 24) as u8,
        })
    }
}

struct XhciEvent {
    event_type: u32,
    completion_code: u8,
    residual: u32,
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

fn setup_packet(request_type: u8, request: u8, value: u16, index: u16, length: u16) -> [u8; 8] {
    let value = value.to_le_bytes();
    let index = index.to_le_bytes();
    let length = length.to_le_bytes();
    [
        request_type,
        request,
        value[0],
        value[1],
        index[0],
        index[1],
        length[0],
        length[1],
    ]
}

fn parse_configuration(bytes: &[u8]) -> Result<ParsedConfiguration, &'static str> {
    if bytes.len() < 9 || bytes[0] < 9 || bytes[1] != 2 {
        return Err("USB configuration descriptor is malformed");
    }
    let total_length = usize::from(u16::from_le_bytes([bytes[2], bytes[3]]));
    if total_length < usize::from(bytes[0]) || total_length > bytes.len() {
        return Err("USB configuration descriptor has an invalid total length");
    }

    let mut interfaces: Vec<UsbInterface> = Vec::new();
    let mut current_interface = None;
    let mut offset = usize::from(bytes[0]);
    while offset < total_length {
        if total_length - offset < 2 {
            return Err("USB descriptor list ends in a truncated header");
        }
        let length = usize::from(bytes[offset]);
        let descriptor_type = bytes[offset + 1];
        if length < 2 || length > total_length - offset {
            return Err("USB configuration contains an invalid descriptor length");
        }
        match descriptor_type {
            4 => {
                if length < 9 {
                    return Err("USB interface descriptor is too short");
                }
                interfaces.push(UsbInterface {
                    number: bytes[offset + 2],
                    alternate_setting: bytes[offset + 3],
                    class: bytes[offset + 5],
                    subclass: bytes[offset + 6],
                    protocol: bytes[offset + 7],
                    endpoints: Vec::new(),
                });
                current_interface = Some(interfaces.len() - 1);
            }
            5 => {
                if length < 7 {
                    return Err("USB endpoint descriptor is too short");
                }
                let Some(interface_index) = current_interface else {
                    return Err("USB endpoint appears before an interface descriptor");
                };
                let max_packet_size =
                    u16::from_le_bytes([bytes[offset + 4], bytes[offset + 5]]) & 0x07FF;
                interfaces[interface_index].endpoints.push(UsbEndpoint {
                    address: bytes[offset + 2],
                    attributes: bytes[offset + 3],
                    max_packet_size,
                    interval: bytes[offset + 6],
                });
            }
            _ => {}
        }
        offset += length;
    }

    Ok(ParsedConfiguration {
        configuration_value: bytes[5],
        interfaces,
    })
}

fn control_endpoint_packet_size(speed: u8) -> Result<u16, &'static str> {
    match speed {
        1 | 2 => Ok(8),
        3 => Ok(64),
        4 => Ok(512),
        _ => Err("USB port reports an unsupported speed ID"),
    }
}

fn prepare_endpoint_context(
    input: &DmaPage,
    context_size: usize,
    endpoint: &ActiveEndpoint,
) -> Result<(), &'static str> {
    let transfer_type = endpoint.descriptor.attributes & 0x03;
    let direction_in = endpoint.descriptor.address & 0x80 != 0;
    let endpoint_type = match (transfer_type, direction_in) {
        (2, false) => 2,
        (2, true) => 6,
        (3, false) => 3,
        (3, true) => 7,
        _ => return Err("unsupported USB endpoint transfer type"),
    };
    if endpoint.descriptor.max_packet_size == 0 {
        return Err("USB endpoint reports a zero maximum packet size");
    }

    let endpoint_context = context_size * (usize::from(endpoint.endpoint_id) + 1);
    let interval = if transfer_type == 3 && endpoint.speed <= 2 {
        let frame_interval = u16::from(endpoint.descriptor.interval.max(1)).next_power_of_two();
        frame_interval.trailing_zeros().saturating_add(3).min(15) as u8
    } else if transfer_type == 3 {
        endpoint.descriptor.interval.saturating_sub(1).min(15)
    } else {
        0
    };
    let max_packet_size = u32::from(endpoint.descriptor.max_packet_size);
    write_dma_u32(input, endpoint_context, u32::from(interval) << 16);
    write_dma_u32(
        input,
        endpoint_context + 4,
        (3 << 1) | (endpoint_type << 3) | (max_packet_size << 16),
    );
    write_dma_u32(
        input,
        endpoint_context + 8,
        endpoint.ring.physical_address() as u32 | TRB_CYCLE,
    );
    write_dma_u32(
        input,
        endpoint_context + 12,
        (endpoint.ring.physical_address() >> 32) as u32,
    );
    write_dma_u32(
        input,
        endpoint_context + 16,
        max_packet_size | (max_packet_size << 16),
    );
    Ok(())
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
        ptr::write_volatile(slot_context.add(4) as *mut u32, u32::from(root_port) << 16);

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
