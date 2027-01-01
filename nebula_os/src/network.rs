use alloc::vec::Vec;
use core::ptr;
use core::sync::atomic::{fence, Ordering};
use spin::Mutex;
use x86_64::instructions::port::Port;
use x86_64::structures::paging::PhysFrame;

const DMA_LIMIT: u64 = 1 << 32;
const QUEUE_LIMIT: u16 = 4096;
const PACKET_BUFFER_SIZE: usize = 2048;
const VIRTIO_NET_HEADER_SIZE: usize = 10;
const VIRTIO_NET_F_MAC: u32 = 1 << 5;
const VIRTIO_STATUS_ACKNOWLEDGE: u8 = 1;
const VIRTIO_STATUS_DRIVER: u8 = 2;
const VIRTIO_STATUS_DRIVER_OK: u8 = 4;
const VIRTIO_STATUS_FEATURES_OK: u8 = 8;
const DESC_F_WRITE: u16 = 2;
const ETHERTYPE_IPV4: u16 = 0x0800;
const ETHERTYPE_ARP: u16 = 0x0806;
const IPV4_ADDRESS: [u8; 4] = [10, 0, 2, 15];
const GATEWAY_ADDRESS: [u8; 4] = [10, 0, 2, 2];
const RESPONSE_TIMEOUT_SECONDS: f64 = 3.0;

static DEVICE: Mutex<Option<VirtioNet>> = Mutex::new(None);

#[derive(Clone, Copy, Debug)]
pub struct NetworkStatus {
    pub mac_address: [u8; 6],
    pub received_packets: u64,
    pub transmitted_packets: u64,
}

impl Drop for DmaPage {
    fn drop(&mut self) {
        if let Err(error) = crate::memory::deallocate_frame(self.frame) {
            crate::serial_println!("virtio-net: failed to release DMA frame: {}", error);
        }
    }
}

struct DmaRegion {
    pages: Vec<DmaPage>,
}

impl DmaRegion {
    fn allocate(size: usize) -> Result<Self, &'static str> {
        let page_count = size.div_ceil(4096);
        let mut pages: Vec<DmaPage> = Vec::with_capacity(page_count);
        for _ in 0..page_count {
            let page = DmaPage::allocate()?;
            if let Some(previous) = pages.last() {
                if page.physical_address() != previous.physical_address() + 4096 {
                    return Err("contiguous virtio network ring memory is unavailable");
                }
            }
            pages.push(page);
        }
        Ok(Self { pages })
    }

    fn physical_address(&self) -> u64 {
        self.pages[0].physical_address()
    }

    fn pointer(&self) -> *mut u8 {
        self.pages[0].pointer()
    }
}

struct DmaPage {
    frame: PhysFrame<x86_64::structures::paging::Size4KiB>,
}

impl DmaPage {
    fn allocate() -> Result<Self, &'static str> {
        let frame = crate::memory::allocate_frame_below(DMA_LIMIT)
            .ok_or("physical memory exhausted while allocating network DMA memory")?;
        unsafe {
            ptr::write_bytes(
                crate::memory::phys_to_virt(frame.start_address()).as_mut_ptr::<u8>(),
                0,
                4096,
            );
        }
        Ok(Self { frame })
    }

    fn physical_address(&self) -> u64 {
        self.frame.start_address().as_u64()
    }

    fn pointer(&self) -> *mut u8 {
        crate::memory::phys_to_virt(self.frame.start_address()).as_mut_ptr()
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VirtQueueDescriptor {
    address: u64,
    length: u32,
    flags: u16,
    next: u16,
}

struct VirtQueue {
    ring: DmaRegion,
    buffers: Vec<DmaPage>,
    size: u16,
    available_index: u16,
    used_index: u16,
}

impl VirtQueue {
    fn create(io_base: u16, queue_index: u16) -> Result<Self, &'static str> {
        let mut selector: Port<u16> = Port::new(io_base + 0x0E);
        let mut queue_size: Port<u16> = Port::new(io_base + 0x0C);
        unsafe { selector.write(queue_index) };
        let maximum = unsafe { queue_size.read() };
        let size = maximum;
        if size < 2 || !size.is_power_of_two() {
            return Err("virtio network queue has an unsupported size");
        }
        if size > QUEUE_LIMIT {
            return Err("virtio network queue exceeds the supported descriptor limit");
        }

        let available_offset = 16 * usize::from(size);
        let used_offset = (available_offset + 4 + 2 * usize::from(size) + 4095) & !4095;
        let ring_size = used_offset + 4 + 8 * usize::from(size);
        let ring = DmaRegion::allocate(ring_size)?;
        let mut buffers = Vec::with_capacity(usize::from(size));
        for _ in 0..size {
            buffers.push(DmaPage::allocate()?);
        }

        let descriptors = ring.pointer().cast::<VirtQueueDescriptor>();
        let mut available_ring: Port<u32> = Port::new(io_base + 0x08);
        unsafe {
            for index in 0..usize::from(size) {
                ptr::write_volatile(
                    descriptors.add(index),
                    VirtQueueDescriptor {
                        address: buffers[index].physical_address(),
                        length: PACKET_BUFFER_SIZE as u32,
                        flags: 0,
                        next: 0,
                    },
                );
            }
            available_ring.write((ring.physical_address() >> 12) as u32);
        }

        let mut queue = Self {
            ring,
            buffers,
            size,
            available_index: 0,
            used_index: 0,
        };
        if queue_index == 0 {
            queue.prime_receive_queue(io_base)?;
        }
        Ok(queue)
    }

    fn available_offset(&self) -> usize {
        16 * usize::from(self.size)
    }

    fn used_offset(&self) -> usize {
        (self.available_offset() + 4 + 2 * usize::from(self.size) + 4095) & !4095
    }

    fn available_index_pointer(&self) -> *mut u16 {
        unsafe { self.ring.pointer().add(self.available_offset() + 2).cast() }
    }

    fn available_ring_pointer(&self) -> *mut u16 {
        unsafe { self.ring.pointer().add(self.available_offset() + 4).cast() }
    }

    fn used_index_pointer(&self) -> *mut u16 {
        unsafe { self.ring.pointer().add(self.used_offset() + 2).cast() }
    }

    fn used_element_pointer(&self, index: u16) -> *mut u32 {
        unsafe {
            self.ring
                .pointer()
                .add(self.used_offset() + 4 + 8 * usize::from(index % self.size))
                .cast()
        }
    }

    fn publish_available(&mut self) {
        fence(Ordering::Release);
        self.available_index = self.available_index.wrapping_add(1);
        unsafe {
            ptr::write_volatile(self.available_index_pointer(), self.available_index);
        }
        fence(Ordering::SeqCst);
    }

    fn prime_receive_queue(&mut self, io_base: u16) -> Result<(), &'static str> {
        let descriptors = self.ring.pointer().cast::<VirtQueueDescriptor>();
        for index in 0..self.size {
            unsafe {
                (*descriptors.add(usize::from(index))).flags = DESC_F_WRITE;
                ptr::write_volatile(self.available_ring_pointer().add(usize::from(index)), index);
            }
        }
        self.available_index = self.size;
        fence(Ordering::Release);
        unsafe {
            ptr::write_volatile(self.available_index_pointer(), self.available_index);
        }
        let mut notify: Port<u16> = Port::new(io_base + 0x10);
        unsafe { notify.write(0) };
        Ok(())
    }

    fn receive(&mut self, io_base: u16, output: &mut [u8]) -> Result<Option<usize>, &'static str> {
        let device_used_index = unsafe { ptr::read_volatile(self.used_index_pointer()) };
        fence(Ordering::Acquire);
        if self.used_index == device_used_index {
            return Ok(None);
        }
        let element = self.used_element_pointer(self.used_index);
        let descriptor_index = unsafe { ptr::read_volatile(element) as u16 };
        let packet_length = unsafe { ptr::read_volatile(element.add(1)) as usize };
        if descriptor_index >= self.size {
            return Err("virtio network device returned an invalid RX descriptor");
        }
        if packet_length > PACKET_BUFFER_SIZE {
            return Err("virtio network device returned an oversized RX packet");
        }
        let buffer = self.buffers[usize::from(descriptor_index)].pointer();
        let length = packet_length.saturating_sub(VIRTIO_NET_HEADER_SIZE);
        let copied = length.min(output.len());
        if packet_length >= VIRTIO_NET_HEADER_SIZE {
            unsafe {
                ptr::copy_nonoverlapping(
                    buffer.add(VIRTIO_NET_HEADER_SIZE),
                    output.as_mut_ptr(),
                    copied,
                );
            }
        }

        let descriptors = self.ring.pointer().cast::<VirtQueueDescriptor>();
        unsafe {
            (*descriptors.add(usize::from(descriptor_index))).flags = DESC_F_WRITE;
            ptr::write_volatile(
                self.available_ring_pointer()
                    .add(usize::from(self.available_index % self.size)),
                descriptor_index,
            );
        }
        self.publish_available();
        self.used_index = self.used_index.wrapping_add(1);
        let mut notify: Port<u16> = Port::new(io_base + 0x10);
        unsafe { notify.write(0) };
        Ok(Some(copied))
    }

    fn transmit(&mut self, io_base: u16, packet: &[u8]) -> Result<(), &'static str> {
        let packet_length = packet.len().max(60);
        if packet_length + VIRTIO_NET_HEADER_SIZE > PACKET_BUFFER_SIZE {
            return Err("network packet exceeds the virtio DMA buffer");
        }
        let device_used_index = unsafe { ptr::read_volatile(self.used_index_pointer()) };
        fence(Ordering::Acquire);
        if self.available_index.wrapping_sub(device_used_index) >= self.size {
            return Err("virtio transmit queue is full");
        }
        let descriptor_index = self.available_index % self.size;
        let buffer = self.buffers[usize::from(descriptor_index)].pointer();
        unsafe {
            ptr::write_bytes(buffer, 0, VIRTIO_NET_HEADER_SIZE + packet_length);
            ptr::copy_nonoverlapping(
                packet.as_ptr(),
                buffer.add(VIRTIO_NET_HEADER_SIZE),
                packet.len(),
            );
            ptr::write_volatile(
                self.ring
                    .pointer()
                    .cast::<VirtQueueDescriptor>()
                    .add(usize::from(descriptor_index)),
                VirtQueueDescriptor {
                    address: self.buffers[usize::from(descriptor_index)].physical_address(),
                    length: (packet_length + VIRTIO_NET_HEADER_SIZE) as u32,
                    flags: 0,
                    next: 0,
                },
            );
            ptr::write_volatile(
                self.available_ring_pointer()
                    .add(usize::from(self.available_index % self.size)),
                descriptor_index,
            );
        }
        self.publish_available();
        let mut notify: Port<u16> = Port::new(io_base + 0x10);
        unsafe { notify.write(1) };
        Ok(())
    }

    fn reclaim_transmitted(&mut self) {
        let device_used_index = unsafe { ptr::read_volatile(self.used_index_pointer()) };
        fence(Ordering::Acquire);
        self.used_index = device_used_index;
    }
}

struct VirtioNet {
    io_base: u16,
    mac_address: [u8; 6],
    rx_queue: VirtQueue,
    tx_queue: VirtQueue,
    received_packets: u64,
    transmitted_packets: u64,
}

impl VirtioNet {
    fn initialize(device: crate::hardware::PciDevice) -> Result<Self, &'static str> {
        if device.vendor_id != 0x1AF4 || device.device_id != 0x1000 {
            return Err("only transitional legacy virtio-net PCI devices are supported");
        }
        crate::hardware::enable_pci_io_and_bus_mastering(device);
        let io_base = (0..6)
            .find_map(|index| crate::hardware::pci_io_bar(device, index).ok())
            .ok_or("virtio network device has no I/O BAR")?;
        if io_base > u16::MAX - 0x20 {
            return Err("virtio network I/O BAR is outside the supported port range");
        }

        let mut status: Port<u8> = Port::new(io_base + 0x12);
        unsafe {
            status.write(0);
            status.write(VIRTIO_STATUS_ACKNOWLEDGE);
            status.write(VIRTIO_STATUS_ACKNOWLEDGE | VIRTIO_STATUS_DRIVER);
        }
        let mut host_features: Port<u32> = Port::new(io_base);
        let offered = unsafe { host_features.read() };
        if offered & VIRTIO_NET_F_MAC == 0 {
            return Err("virtio network device does not provide a MAC address");
        }
        let mut guest_features: Port<u32> = Port::new(io_base + 0x04);
        unsafe {
            guest_features.write(VIRTIO_NET_F_MAC);
            status.write(
                VIRTIO_STATUS_ACKNOWLEDGE | VIRTIO_STATUS_DRIVER | VIRTIO_STATUS_FEATURES_OK,
            );
            if status.read() & VIRTIO_STATUS_FEATURES_OK == 0 {
                return Err("virtio network device rejected negotiated features");
            }
        }

        let rx_queue = VirtQueue::create(io_base, 0)?;
        let tx_queue = VirtQueue::create(io_base, 1)?;
        let mut mac_address = [0; 6];
        for (index, byte) in mac_address.iter_mut().enumerate() {
            let mut port: Port<u8> = Port::new(io_base + 0x14 + index as u16);
            *byte = unsafe { port.read() };
        }
        unsafe {
            status.write(
                VIRTIO_STATUS_ACKNOWLEDGE
                    | VIRTIO_STATUS_DRIVER
                    | VIRTIO_STATUS_FEATURES_OK
                    | VIRTIO_STATUS_DRIVER_OK,
            );
        }
        Ok(Self {
            io_base,
            mac_address,
            rx_queue,
            tx_queue,
            received_packets: 0,
            transmitted_packets: 0,
        })
    }
}

pub fn init() {
    let Some(inventory) = crate::hardware::inventory() else {
        crate::serial_print!("virtio-net: PCI inventory is unavailable\n");
        return;
    };
    let device = inventory.pci_devices.iter().copied().find(|device| {
        device.class == 0x02 && device.vendor_id == 0x1AF4 && device.device_id == 0x1000
    });
    let Some(device) = device else {
        crate::serial_print!("virtio-net: no supported transitional device found\n");
        return;
    };
    match VirtioNet::initialize(device) {
        Ok(network) => {
            crate::serial_print!(
                "virtio-net: initialized MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}\n",
                network.mac_address[0],
                network.mac_address[1],
                network.mac_address[2],
                network.mac_address[3],
                network.mac_address[4],
                network.mac_address[5],
            );
            *DEVICE.lock() = Some(network);
        }
        Err(error) => {
            crate::serial_print!("virtio-net: initialization failed: {}\n", error);
        }
    }
}

pub fn status() -> Option<NetworkStatus> {
    DEVICE.lock().as_ref().map(|device| NetworkStatus {
        mac_address: device.mac_address,
        received_packets: device.received_packets,
        transmitted_packets: device.transmitted_packets,
    })
}

fn send_packet(packet: &[u8]) -> Result<(), &'static str> {
    let mut device = DEVICE.lock();
    let device = device
        .as_mut()
        .ok_or("virtio network interface is unavailable")?;
    device.tx_queue.reclaim_transmitted();
    device.tx_queue.transmit(device.io_base, packet)?;
    device.transmitted_packets = device.transmitted_packets.saturating_add(1);
    Ok(())
}

fn receive_packet(output: &mut [u8]) -> Result<Option<usize>, &'static str> {
    let mut device = DEVICE.lock();
    let device = device
        .as_mut()
        .ok_or("virtio network interface is unavailable")?;
    let packet = device.rx_queue.receive(device.io_base, output)?;
    if packet.is_some() {
        device.received_packets = device.received_packets.saturating_add(1);
    }
    Ok(packet)
}

pub fn http_get(
    destination: [u8; 4],
    port: u16,
    path: &str,
    output: &mut [u8],
) -> Result<usize, &'static str> {
    let host = alloc::format!(
        "{}.{}.{}.{}",
        destination[0],
        destination[1],
        destination[2],
        destination[3]
    );
    http_get_host(&host, port, path, output)
}

pub fn http_get_host(
    host: &str,
    port: u16,
    path: &str,
    output: &mut [u8],
) -> Result<usize, &'static str> {
    if port == 0
        || path.is_empty()
        || !path.starts_with('/')
        || path.len() > 256
        || path.bytes().any(|byte| !(0x21..=0x7E).contains(&byte))
    {
        return Err("URL path or port is invalid");
    }
    let destination = resolve_host(host)?;
    let mac = status()
        .ok_or("virtio network interface is unavailable")?
        .mac_address;
    let next_hop_ip = if destination[0..3] == IPV4_ADDRESS[0..3] {
        destination
    } else {
        GATEWAY_ADDRESS
    };
    let next_hop_mac = resolve_arp(mac, next_hop_ip)?;
    fetch_http_over_tcp(mac, next_hop_mac, destination, host, port, path, output)
}

fn resolve_host(host: &str) -> Result<[u8; 4], &'static str> {
    if host.is_empty()
        || host.len() > 253
        || host.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
    {
        return Err("hostname is invalid");
    }
    let mut address = [0; 4];
    let mut parts = host.split('.');
    let mut numeric = true;
    for octet in &mut address {
        match parts.next().and_then(|part| part.parse::<u8>().ok()) {
            Some(value) => *octet = value,
            None => {
                numeric = false;
                break;
            }
        }
    }
    if numeric && parts.next().is_none() {
        return Ok(address);
    }
    dns_lookup(host)
}

fn dns_lookup(host: &str) -> Result<[u8; 4], &'static str> {
    let mut query = Vec::with_capacity(12 + host.len() + 6);
    let transaction_id = crate::rdtsc() as u16;
    query.extend_from_slice(&transaction_id.to_be_bytes());
    query.extend_from_slice(&0x0100u16.to_be_bytes());
    query.extend_from_slice(&1u16.to_be_bytes());
    query.extend_from_slice(&0u16.to_be_bytes());
    query.extend_from_slice(&0u16.to_be_bytes());
    query.extend_from_slice(&0u16.to_be_bytes());
    for label in host.split('.') {
        if label.is_empty() || label.len() > 63 || !label.is_ascii() {
            return Err("DNS hostname contains an invalid label");
        }
        query.push(label.len() as u8);
        query.extend_from_slice(label.as_bytes());
    }
    query.push(0);
    query.extend_from_slice(&1u16.to_be_bytes());
    query.extend_from_slice(&1u16.to_be_bytes());

    let mac = status()
        .ok_or("virtio network interface is unavailable")?
        .mac_address;
    let resolver = [10, 0, 2, 3];
    let resolver_mac = resolve_arp(mac, resolver)?;
    let source_port = 40000 + (transaction_id % 20000);
    let mut packet = alloc::vec![0; 14 + 20 + 8 + query.len()];
    packet[..6].copy_from_slice(&resolver_mac);
    packet[6..12].copy_from_slice(&mac);
    packet[12..14].copy_from_slice(&ETHERTYPE_IPV4.to_be_bytes());
    let ip = &mut packet[14..34];
    ip[0] = 0x45;
    ip[2..4].copy_from_slice(&((20 + 8 + query.len()) as u16).to_be_bytes());
    ip[4..6].copy_from_slice(&transaction_id.to_be_bytes());
    ip[6..8].copy_from_slice(&0x4000u16.to_be_bytes());
    ip[8] = 64;
    ip[9] = 17;
    ip[12..16].copy_from_slice(&IPV4_ADDRESS);
    ip[16..20].copy_from_slice(&resolver);
    let ip_checksum = checksum(ip);
    ip[10..12].copy_from_slice(&ip_checksum.to_be_bytes());
    let udp = &mut packet[34..42 + query.len()];
    udp[0..2].copy_from_slice(&source_port.to_be_bytes());
    udp[2..4].copy_from_slice(&53u16.to_be_bytes());
    udp[4..6].copy_from_slice(&((8 + query.len()) as u16).to_be_bytes());
    udp[8..].copy_from_slice(&query);
    send_packet(&packet)?;

    let start = crate::time::uptime();
    let mut frame = [0u8; PACKET_BUFFER_SIZE];
    while crate::time::uptime() - start < RESPONSE_TIMEOUT_SECONDS {
        if let Some(length) = receive_packet(&mut frame)? {
            if let Some(address) = parse_dns_response(&frame[..length], transaction_id, source_port)
            {
                return Ok(address);
            }
        }
        core::hint::spin_loop();
    }
    Err("DNS lookup timed out")
}

fn parse_dns_response(frame: &[u8], transaction_id: u16, source_port: u16) -> Option<[u8; 4]> {
    if frame.len() < 14 + 20 + 8 || u16::from_be_bytes([frame[12], frame[13]]) != ETHERTYPE_IPV4 {
        return None;
    }
    let ip = &frame[14..];
    if ip[0] >> 4 != 4 || ip[9] != 17 || ip[12..16] != [10, 0, 2, 3] {
        return None;
    }
    let ip_header_length = usize::from(ip[0] & 0x0F) * 4;
    if ip_header_length < 20 || ip.len() < ip_header_length + 8 {
        return None;
    }
    let udp = &ip[ip_header_length..];
    if u16::from_be_bytes([udp[0], udp[1]]) != 53
        || u16::from_be_bytes([udp[2], udp[3]]) != source_port
    {
        return None;
    }
    let udp_length = usize::from(u16::from_be_bytes([udp[4], udp[5]]));
    if udp_length < 20 || udp_length > udp.len() {
        return None;
    }
    let dns = &udp[8..udp_length];
    if dns.len() < 12
        || u16::from_be_bytes([dns[0], dns[1]]) != transaction_id
        || u16::from_be_bytes([dns[2], dns[3]]) & 0x8000 == 0
        || u16::from_be_bytes([dns[2], dns[3]]) & 0x000F != 0
    {
        return None;
    }
    let questions = usize::from(u16::from_be_bytes([dns[4], dns[5]]));
    let answers = usize::from(u16::from_be_bytes([dns[6], dns[7]]));
    let mut offset = 12;
    for _ in 0..questions {
        offset = skip_dns_name(dns, offset)?;
        offset = offset.checked_add(4)?;
        if offset > dns.len() {
            return None;
        }
    }
    for _ in 0..answers {
        offset = skip_dns_name(dns, offset)?;
        if offset.checked_add(10)? > dns.len() {
            return None;
        }
        let record_type = u16::from_be_bytes([dns[offset], dns[offset + 1]]);
        let record_class = u16::from_be_bytes([dns[offset + 2], dns[offset + 3]]);
        let record_length = usize::from(u16::from_be_bytes([dns[offset + 8], dns[offset + 9]]));
        offset += 10;
        if offset.checked_add(record_length)? > dns.len() {
            return None;
        }
        if record_type == 1 && record_class == 1 && record_length == 4 {
            return Some(dns[offset..offset + 4].try_into().ok()?);
        }
        offset += record_length;
    }
    None
}

fn skip_dns_name(message: &[u8], mut offset: usize) -> Option<usize> {
    loop {
        let length = *message.get(offset)?;
        if length & 0xC0 == 0xC0 {
            message.get(offset + 1)?;
            return Some(offset + 2);
        }
        if length & 0xC0 != 0 {
            return None;
        }
        offset += 1;
        if length == 0 {
            return Some(offset);
        }
        offset = offset.checked_add(usize::from(length))?;
        if offset > message.len() {
            return None;
        }
    }
}

fn resolve_arp(mac: [u8; 6], target_ip: [u8; 4]) -> Result<[u8; 6], &'static str> {
    let mut request = [0u8; 42];
    request[0..6].fill(0xFF);
    request[6..12].copy_from_slice(&mac);
    request[12..14].copy_from_slice(&ETHERTYPE_ARP.to_be_bytes());
    request[14..16].copy_from_slice(&1u16.to_be_bytes());
    request[16..18].copy_from_slice(&ETHERTYPE_IPV4.to_be_bytes());
    request[18] = 6;
    request[19] = 4;
    request[20..22].copy_from_slice(&1u16.to_be_bytes());
    request[22..28].copy_from_slice(&mac);
    request[28..32].copy_from_slice(&IPV4_ADDRESS);
    request[38..42].copy_from_slice(&target_ip);
    send_packet(&request)?;

    let start = crate::time::uptime();
    let mut frame = [0u8; PACKET_BUFFER_SIZE];
    while crate::time::uptime() - start < RESPONSE_TIMEOUT_SECONDS {
        if let Some(length) = receive_packet(&mut frame)? {
            if length >= 42
                && u16::from_be_bytes([frame[12], frame[13]]) == ETHERTYPE_ARP
                && frame[20..22] == 2u16.to_be_bytes()
                && frame[38..42] == IPV4_ADDRESS
                && frame[28..32] == target_ip
            {
                return Ok(frame[22..28].try_into().unwrap());
            }
        }
        core::hint::spin_loop();
    }
    Err("ARP resolution timed out")
}

fn fetch_http_over_tcp(
    mac: [u8; 6],
    peer_mac: [u8; 6],
    destination: [u8; 4],
    host: &str,
    port: u16,
    path: &str,
    output: &mut [u8],
) -> Result<usize, &'static str> {
    let initial_sequence = crate::rdtsc() as u32;
    let local_port = 49152 + (initial_sequence as u16 % 16384);
    let mut local_sequence = initial_sequence;
    let mut remote_sequence: u32;
    let mut packet = [0u8; 1500];
    let mut frame = [0u8; PACKET_BUFFER_SIZE];

    let syn_length = build_tcp_packet(
        &mut packet,
        mac,
        peer_mac,
        destination,
        port,
        local_port,
        local_sequence,
        0,
        0x02,
        &[],
    );
    send_packet(&packet[..syn_length])?;
    let syn_start = crate::time::uptime();
    loop {
        if crate::time::uptime() - syn_start >= RESPONSE_TIMEOUT_SECONDS {
            return Err("TCP connection timed out");
        }
        if let Some(length) = receive_packet(&mut frame)? {
            if let Some((sequence, acknowledgement, flags, _payload)) =
                parse_tcp_packet(&frame[..length], destination, local_port, port)
            {
                if flags & 0x12 == 0x12 && acknowledgement == local_sequence.wrapping_add(1) {
                    remote_sequence = sequence.wrapping_add(1);
                    local_sequence = local_sequence.wrapping_add(1);
                    break;
                }
            }
        }
        core::hint::spin_loop();
    }

    let ack_length = build_tcp_packet(
        &mut packet,
        mac,
        peer_mac,
        destination,
        port,
        local_port,
        local_sequence,
        remote_sequence,
        0x10,
        &[],
    );
    send_packet(&packet[..ack_length])?;

    let mut request = Vec::with_capacity(path.len() + 96);
    request.extend_from_slice(b"GET ");
    request.extend_from_slice(path.as_bytes());
    request.extend_from_slice(b" HTTP/1.0\r\nHost: ");
    request.extend_from_slice(host.as_bytes());
    request.extend_from_slice(b"\r\nConnection: close\r\n\r\n");
    let request_length = build_tcp_packet(
        &mut packet,
        mac,
        peer_mac,
        destination,
        port,
        local_port,
        local_sequence,
        remote_sequence,
        0x18,
        &request,
    );
    send_packet(&packet[..request_length])?;
    local_sequence = local_sequence.wrapping_add(request.len() as u32);

    let mut output_length = 0;
    let response_start = crate::time::uptime();
    while crate::time::uptime() - response_start < RESPONSE_TIMEOUT_SECONDS {
        if let Some(length) = receive_packet(&mut frame)? {
            let Some((sequence, acknowledgement, flags, payload)) =
                parse_tcp_packet(&frame[..length], destination, local_port, port)
            else {
                continue;
            };
            if acknowledgement != local_sequence {
                continue;
            }
            if !payload.is_empty() && sequence == remote_sequence {
                let copied = payload.len().min(output.len() - output_length);
                output[output_length..output_length + copied].copy_from_slice(payload);
                output_length += copied;
                remote_sequence = remote_sequence.wrapping_add(payload.len() as u32);
            }
            if flags & 0x01 != 0 {
                remote_sequence = remote_sequence.wrapping_add(1);
            }
            if !payload.is_empty() || flags & 0x01 != 0 {
                let ack_length = build_tcp_packet(
                    &mut packet,
                    mac,
                    peer_mac,
                    destination,
                    port,
                    local_port,
                    local_sequence,
                    remote_sequence,
                    0x10,
                    &[],
                );
                send_packet(&packet[..ack_length])?;
            }
            if flags & 0x01 != 0 || output_length == output.len() {
                break;
            }
        }
        core::hint::spin_loop();
    }
    if output_length == 0 {
        Err("HTTP server returned no response")
    } else {
        Ok(output_length)
    }
}

fn build_tcp_packet(
    output: &mut [u8],
    source_mac: [u8; 6],
    destination_mac: [u8; 6],
    destination_ip: [u8; 4],
    destination_port: u16,
    source_port: u16,
    sequence: u32,
    acknowledgement: u32,
    flags: u8,
    payload: &[u8],
) -> usize {
    let ip_length = 20 + 20 + payload.len();
    let frame_length = 14 + ip_length;
    output[..frame_length].fill(0);
    output[..6].copy_from_slice(&destination_mac);
    output[6..12].copy_from_slice(&source_mac);
    output[12..14].copy_from_slice(&ETHERTYPE_IPV4.to_be_bytes());
    let ip = &mut output[14..34];
    ip[0] = 0x45;
    ip[2..4].copy_from_slice(&(ip_length as u16).to_be_bytes());
    ip[4..6].copy_from_slice(&(sequence as u16).to_be_bytes());
    ip[6..8].copy_from_slice(&0x4000u16.to_be_bytes());
    ip[8] = 64;
    ip[9] = 6;
    ip[12..16].copy_from_slice(&IPV4_ADDRESS);
    ip[16..20].copy_from_slice(&destination_ip);
    let ip_checksum = checksum(ip);
    ip[10..12].copy_from_slice(&ip_checksum.to_be_bytes());

    let tcp = &mut output[34..frame_length];
    tcp[0..2].copy_from_slice(&source_port.to_be_bytes());
    tcp[2..4].copy_from_slice(&destination_port.to_be_bytes());
    tcp[4..8].copy_from_slice(&sequence.to_be_bytes());
    tcp[8..12].copy_from_slice(&acknowledgement.to_be_bytes());
    tcp[12] = 5 << 4;
    tcp[13] = flags;
    tcp[14..16].copy_from_slice(&4096u16.to_be_bytes());
    tcp[20..].copy_from_slice(payload);
    let tcp_checksum = transport_checksum(IPV4_ADDRESS, destination_ip, 6, tcp);
    tcp[16..18].copy_from_slice(&tcp_checksum.to_be_bytes());
    frame_length
}

fn parse_tcp_packet<'a>(
    frame: &'a [u8],
    destination_ip: [u8; 4],
    local_port: u16,
    remote_port: u16,
) -> Option<(u32, u32, u8, &'a [u8])> {
    if frame.len() < 54 || u16::from_be_bytes([frame[12], frame[13]]) != ETHERTYPE_IPV4 {
        return None;
    }
    let ip = &frame[14..];
    if ip[0] >> 4 != 4 || ip[9] != 6 || ip[16..20] != IPV4_ADDRESS {
        return None;
    }
    let ip_header_length = usize::from(ip[0] & 0x0F) * 4;
    if ip_header_length < 20 || ip.len() < ip_header_length + 20 {
        return None;
    }
    let source_ip: [u8; 4] = ip[12..16].try_into().ok()?;
    if source_ip != destination_ip {
        return None;
    }
    let tcp = &ip[ip_header_length..];
    if u16::from_be_bytes([tcp[0], tcp[1]]) != remote_port
        || u16::from_be_bytes([tcp[2], tcp[3]]) != local_port
    {
        return None;
    }
    let tcp_header_length = usize::from(tcp[12] >> 4) * 4;
    if tcp_header_length < 20 || tcp.len() < tcp_header_length {
        return None;
    }
    let total_length = usize::from(u16::from_be_bytes([ip[2], ip[3]]));
    let packet_end = total_length.checked_sub(ip_header_length)?;
    if packet_end > tcp.len() || packet_end < tcp_header_length {
        return None;
    }
    Some((
        u32::from_be_bytes(tcp[4..8].try_into().ok()?),
        u32::from_be_bytes(tcp[8..12].try_into().ok()?),
        tcp[13],
        &tcp[tcp_header_length..packet_end],
    ))
}

fn checksum(data: &[u8]) -> u16 {
    let mut sum = 0u32;
    for chunk in data.chunks(2) {
        let word = if chunk.len() == 2 {
            u16::from_be_bytes([chunk[0], chunk[1]])
        } else {
            u16::from_be_bytes([chunk[0], 0])
        };
        sum += u32::from(word);
    }
    while sum >> 16 != 0 {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    !(sum as u16)
}

fn transport_checksum(source: [u8; 4], destination: [u8; 4], protocol: u8, data: &[u8]) -> u16 {
    let mut pseudo = Vec::with_capacity(12 + data.len() + 1);
    pseudo.extend_from_slice(&source);
    pseudo.extend_from_slice(&destination);
    pseudo.push(0);
    pseudo.push(protocol);
    pseudo.extend_from_slice(&(data.len() as u16).to_be_bytes());
    pseudo.extend_from_slice(data);
    checksum(&pseudo)
}
