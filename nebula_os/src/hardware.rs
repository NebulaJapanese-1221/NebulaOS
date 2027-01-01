use alloc::vec::Vec;
use core::ptr;
use core::sync::atomic::{AtomicU64, Ordering};
use multiboot2::{BootInformation, BootInformationHeader};
use spin::Mutex;
use x86_64::instructions::port::Port;
use x86_64::PhysAddr;

const MAX_MAPPED_PHYSICAL_ADDRESS: u64 = crate::memory::MAX_PHYSICAL_ADDRESS;
const ACPI_HEADER_SIZE: usize = 36;
const MAX_ACPI_TABLE_SIZE: usize = 1 << 20;
const PCI_CONFIG_ADDRESS: u16 = 0xCF8;
const PCI_CONFIG_DATA: u16 = 0xCFC;
const IA32_APIC_BASE: u32 = 0x1B;
const APIC_BASE_MASK: u64 = 0x0000_000F_FFFF_F000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PciDevice {
    pub bus: u8,
    pub device: u8,
    pub function: u8,
    pub vendor_id: u16,
    pub device_id: u16,
    pub class: u8,
    pub subclass: u8,
    pub programming_interface: u8,
}

impl InterruptController for LocalApic {
    fn end_of_interrupt(&self, _irq: u8) {
        LocalApic::end_of_interrupt(self);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IoApicInfo {
    pub id: u8,
    pub address: u32,
    pub global_interrupt_base: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InterruptOverride {
    pub source_irq: u8,
    pub global_interrupt: u32,
    pub active_low: bool,
    pub level_triggered: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AcpiInfo {
    pub local_apic_address: u64,
    pub io_apics: Vec<IoApicInfo>,
    pub interrupt_overrides: Vec<InterruptOverride>,
    pub table_count: usize,
}

#[derive(Clone)]
pub struct HardwareInventory {
    pub acpi: Option<AcpiInfo>,
    pub pci_devices: Vec<PciDevice>,
    pub local_apic: Option<LocalApic>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalApic {
    base: u64,
}

#[derive(Clone, Copy)]
struct IoApicRoute {
    address: u64,
    register: u8,
    low: u32,
    high: u32,
}

pub trait PciDriver {
    fn name(&self) -> &'static str;
    fn matches(&self, device: &PciDevice) -> bool;
    fn initialize(&self, device: &PciDevice) -> Result<(), &'static str>;
}

pub trait InterruptController {
    fn end_of_interrupt(&self, irq: u8);
}

pub struct LegacyPic;

impl InterruptController for LegacyPic {
    fn end_of_interrupt(&self, irq: u8) {
        crate::interrupts::send_pic_eoi(irq);
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct AcpiSdtHeader {
    signature: [u8; 4],
    length: u32,
    revision: u8,
    checksum: u8,
    oem_id: [u8; 6],
    oem_table_id: [u8; 8],
    oem_revision: u32,
    creator_id: u32,
    creator_revision: u32,
}

static INVENTORY: Mutex<Option<HardwareInventory>> = Mutex::new(None);
static LOCAL_APIC_BASE: AtomicU64 = AtomicU64::new(0);
static IO_APIC_ROUTES: Mutex<[Option<IoApicRoute>; 16]> = Mutex::new([None; 16]);

pub fn init(boot_info_address: u64) -> Result<(), &'static str> {
    let boot_info_ptr = usize::try_from(boot_info_address)
        .map_err(|_| "Multiboot information address is not representable")?
        as *const BootInformationHeader;
    let boot_info = unsafe { BootInformation::load(boot_info_ptr) }
        .map_err(|_| "Multiboot information is invalid")?;

    let pci_devices = scan_pci();
    let acpi = match discover_acpi(&boot_info) {
        Ok(info) => Some(info),
        Err(error) => {
            crate::serial_print!("ACPI discovery unavailable: {}\n", error);
            None
        }
    };
    let local_apic =
        acpi.as_ref().and_then(
            |info| match LocalApic::initialize(info.local_apic_address) {
                Ok(apic) => Some(apic),
                Err(error) => {
                    crate::serial_print!("Local APIC initialization unavailable: {}\n", error);
                    None
                }
            },
        );
    if let (Some(info), Some(apic)) = (acpi.as_ref(), local_apic.as_ref()) {
        match configure_io_apics(info, apic) {
            Ok(()) => {
                crate::interrupts::disable_pic();
                crate::serial_print!("Interrupt routing: IO APIC enabled\n");
            }
            Err(error) => {
                crate::serial_print!("IO APIC routing unavailable: {}\n", error);
                apic.disable();
            }
        }
    }

    crate::serial_print!(
        "Hardware discovery: {} PCI functions, {} IO APICs, local APIC {}\n",
        pci_devices.len(),
        acpi.as_ref().map_or(0, |info| info.io_apics.len()),
        if apic_enabled() {
            "enabled"
        } else {
            "disabled"
        }
    );

    *INVENTORY.lock() = Some(HardwareInventory {
        acpi,
        pci_devices,
        local_apic,
    });
    Ok(())
}

pub fn inventory() -> Option<HardwareInventory> {
    INVENTORY.lock().clone()
}

impl LocalApic {
    fn initialize(base: u64) -> Result<Self, &'static str> {
        if base == 0
            || base % 4096 != 0
            || base
                .checked_add(4096)
                .map_or(true, |end| end > MAX_MAPPED_PHYSICAL_ADDRESS)
        {
            return Err("local APIC address is outside the mapped physical range");
        }
        crate::memory::map_mmio(base)?;

        let apic_feature = core::arch::x86_64::__cpuid(1).edx & (1 << 9) != 0;
        if !apic_feature {
            return Err("processor does not advertise local APIC support");
        }

        let eax: u32;
        let edx: u32;
        unsafe {
            core::arch::asm!(
                "rdmsr",
                in("ecx") IA32_APIC_BASE,
                out("eax") eax,
                out("edx") edx,
                options(nostack, preserves_flags)
            );
        }
        let mut apic_base_msr = (u64::from(edx) << 32) | u64::from(eax);
        if apic_base_msr & (1 << 10) != 0 {
            return Err("x2APIC mode is active but unsupported by this driver");
        }
        apic_base_msr = (apic_base_msr & !APIC_BASE_MASK) | base | (1 << 11);
        unsafe {
            core::arch::asm!(
                "wrmsr",
                in("ecx") IA32_APIC_BASE,
                in("eax") apic_base_msr as u32,
                in("edx") (apic_base_msr >> 32) as u32,
                options(nostack, preserves_flags)
            );
        }

        let base = crate::memory::phys_to_virt(PhysAddr::new(base)).as_u64();
        let apic = Self { base };
        apic.write_register(0x80, 0);
        apic.write_register(0x320, 1 << 16);
        apic.write_register(0x350, 1 << 16);
        apic.write_register(0x360, 1 << 16);
        apic.write_register(0x370, 1 << 16);
        let spurious_vector = (apic.read_register(0xF0) & !0xFF) | 0xFF | (1 << 8);
        apic.write_register(0xF0, spurious_vector);
        Ok(apic)
    }

    pub fn end_of_interrupt(&self) {
        self.write_register(0xB0, 0);
    }

    fn id(&self) -> u8 {
        (self.read_register(0x20) >> 24) as u8
    }

    fn disable(&self) {
        let eax: u32;
        let edx: u32;
        unsafe {
            core::arch::asm!(
                "rdmsr",
                in("ecx") IA32_APIC_BASE,
                out("eax") eax,
                out("edx") edx,
                options(nostack, preserves_flags)
            );
        }
        let apic_base_msr = ((u64::from(edx) << 32) | u64::from(eax)) & !(1 << 11);
        unsafe {
            core::arch::asm!(
                "wrmsr",
                in("ecx") IA32_APIC_BASE,
                in("eax") apic_base_msr as u32,
                in("edx") (apic_base_msr >> 32) as u32,
                options(nostack, preserves_flags)
            );
        }
    }

    fn read_register(&self, offset: usize) -> u32 {
        unsafe { ptr::read_volatile((self.base as usize + offset) as *const u32) }
    }

    fn write_register(&self, offset: usize, value: u32) {
        unsafe {
            ptr::write_volatile((self.base as usize + offset) as *mut u32, value);
        }
    }
}

pub fn apic_enabled() -> bool {
    LOCAL_APIC_BASE.load(Ordering::Acquire) != 0
}

pub fn send_apic_eoi() -> bool {
    let base = LOCAL_APIC_BASE.load(Ordering::Acquire);
    if base == 0 {
        return false;
    }
    unsafe {
        ptr::write_volatile((base as usize + 0xB0) as *mut u32, 0);
    }
    true
}

pub fn set_apic_irq_mask(irq: u8, masked: bool) -> bool {
    let route = match IO_APIC_ROUTES.lock().get(irq as usize).copied().flatten() {
        Some(route) => route,
        None => return false,
    };
    let low = if masked {
        route.low | (1 << 16)
    } else {
        route.low & !(1 << 16)
    };
    io_apic_write(route.address, route.register + 1, route.high);
    io_apic_write(route.address, route.register, low);
    true
}

fn configure_io_apics(info: &AcpiInfo, local_apic: &LocalApic) -> Result<(), &'static str> {
    if info.io_apics.is_empty() {
        return Err("ACPI MADT contains no IO APICs");
    }

    let mut ranges = Vec::new();
    for io_apic in &info.io_apics {
        crate::memory::map_mmio(u64::from(io_apic.address))?;
        let address =
            crate::memory::phys_to_virt(PhysAddr::new(u64::from(io_apic.address))).as_u64();
        let version = io_apic_read(address, 1);
        let entry_count = ((version >> 16) & 0xFF) + 1;
        let end = io_apic
            .global_interrupt_base
            .checked_add(entry_count)
            .ok_or("IO APIC interrupt range overflows")?;
        for pin in 0..entry_count {
            let register = u8::try_from(0x10 + pin * 2)
                .map_err(|_| "IO APIC redirection table is too large")?;
            io_apic_write(address, register, 1 << 16);
            io_apic_write(address, register + 1, 0);
        }
        ranges.push((address, io_apic.global_interrupt_base, end));
    }

    for (index, (_, start, end)) in ranges.iter().enumerate() {
        if ranges
            .iter()
            .skip(index + 1)
            .any(|(_, other_start, other_end)| start < other_end && other_start < end)
        {
            return Err("IO APIC global interrupt ranges overlap");
        }
    }

    let mut routes = [None; 16];
    for irq in 0..16u8 {
        if irq == 2 {
            continue;
        }
        let override_entry = info
            .interrupt_overrides
            .iter()
            .find(|entry| entry.source_irq == irq);
        let global_interrupt = override_entry
            .map(|entry| entry.global_interrupt)
            .unwrap_or(u32::from(irq));
        let Some((address, _, _)) = ranges
            .iter()
            .find(|(_, start, end)| *start <= global_interrupt && global_interrupt < *end)
        else {
            if matches!(irq, 0 | 1 | 12) {
                return Err("IO APICs do not cover a required legacy IRQ");
            }
            continue;
        };
        let io_apic = info
            .io_apics
            .iter()
            .zip(ranges.iter())
            .find(|(_, range)| range.0 == *address)
            .map(|(io_apic, _)| io_apic)
            .ok_or("IO APIC range has no controller")?;
        let pin = global_interrupt - io_apic.global_interrupt_base;
        let register =
            u8::try_from(0x10 + pin * 2).map_err(|_| "IO APIC redirection table is too large")?;
        let mut low = u32::from(32 + irq) | (1 << 16);
        let high = u32::from(local_apic.id()) << 24;
        if override_entry.is_some_and(|entry| entry.active_low) {
            low |= 1 << 13;
        }
        if override_entry.is_some_and(|entry| entry.level_triggered) {
            low |= 1 << 15;
        }
        let route = IoApicRoute {
            address: *address,
            register,
            low,
            high,
        };
        io_apic_write(route.address, route.register + 1, route.high);
        io_apic_write(route.address, route.register, route.low);
        routes[irq as usize] = Some(route);
    }

    *IO_APIC_ROUTES.lock() = routes;
    LOCAL_APIC_BASE.store(local_apic.base, Ordering::Release);
    Ok(())
}

fn io_apic_read(address: u64, register: u8) -> u32 {
    unsafe {
        ptr::write_volatile(address as *mut u32, u32::from(register));
        ptr::read_volatile((address + 0x10) as *const u32)
    }
}

fn io_apic_write(address: u64, register: u8, value: u32) {
    unsafe {
        ptr::write_volatile(address as *mut u32, u32::from(register));
        ptr::write_volatile((address + 0x10) as *mut u32, value);
    }
}

fn scan_pci() -> Vec<PciDevice> {
    let mut devices = Vec::new();
    for bus in 0..=u8::MAX {
        for device in 0..32u8 {
            let identity = pci_read_config(bus, device, 0, 0);
            if identity as u16 == u16::MAX {
                continue;
            }

            let header_type = (pci_read_config(bus, device, 0, 0x0C) >> 16) as u8;
            let function_count = if header_type & 0x80 != 0 { 8 } else { 1 };
            for function in 0..function_count {
                let identity = if function == 0 {
                    identity
                } else {
                    pci_read_config(bus, device, function, 0)
                };
                let vendor_id = identity as u16;
                if vendor_id == u16::MAX {
                    continue;
                }

                let class_info = pci_read_config(bus, device, function, 0x08);
                devices.push(PciDevice {
                    bus,
                    device,
                    function,
                    vendor_id,
                    device_id: (identity >> 16) as u16,
                    class: (class_info >> 24) as u8,
                    subclass: (class_info >> 16) as u8,
                    programming_interface: (class_info >> 8) as u8,
                });
            }
        }
    }
    devices
}

fn pci_read_config(bus: u8, device: u8, function: u8, offset: u8) -> u32 {
    let address = 0x8000_0000
        | (u32::from(bus) << 16)
        | (u32::from(device) << 11)
        | (u32::from(function) << 8)
        | u32::from(offset & 0xFC);
    x86_64::instructions::interrupts::without_interrupts(|| unsafe {
        let mut address_port: Port<u32> = Port::new(PCI_CONFIG_ADDRESS);
        let mut data_port: Port<u32> = Port::new(PCI_CONFIG_DATA);
        address_port.write(address);
        data_port.read()
    })
}

pub fn enable_pci_memory_and_bus_mastering(device: PciDevice) {
    let command = pci_read_config(device.bus, device.device, device.function, 0x04) as u16;
    pci_write_config(
        device.bus,
        device.device,
        device.function,
        0x04,
        u32::from(command | (1 << 1) | (1 << 2)),
    );
}

pub fn enable_pci_io_and_bus_mastering(device: PciDevice) {
    let command = pci_read_config(device.bus, device.device, device.function, 0x04) as u16;
    pci_write_config(
        device.bus,
        device.device,
        device.function,
        0x04,
        u32::from(command | 1 | (1 << 2)),
    );
}

pub fn pci_io_bar(device: PciDevice, index: u8) -> Result<u16, &'static str> {
    if index >= 6 {
        return Err("PCI BAR index is out of range");
    }
    let low = pci_read_config(device.bus, device.device, device.function, 0x10 + index * 4);
    if low & 1 == 0 {
        return Err("PCI BAR is not an I/O BAR");
    }
    let base = (low & !0x3) as u16;
    if base == 0 {
        return Err("PCI I/O BAR is unassigned");
    }
    Ok(base)
}

pub fn pci_memory_bar(device: PciDevice, index: u8) -> Result<u64, &'static str> {
    if index >= 6 {
        return Err("PCI BAR index is out of range");
    }

    let offset = 0x10 + index * 4;
    let low = pci_read_config(device.bus, device.device, device.function, offset);
    if low & 1 != 0 {
        return Err("PCI BAR is an I/O BAR, not a memory BAR");
    }

    let bar_type = (low >> 1) & 0x3;
    let base = match bar_type {
        0 => u64::from(low & !0xF),
        2 if index < 5 => {
            let high = pci_read_config(device.bus, device.device, device.function, offset + 4);
            (u64::from(high) << 32) | u64::from(low & !0xF)
        }
        2 => return Err("64-bit PCI BAR extends past the final BAR slot"),
        _ => return Err("PCI BAR uses a reserved memory type"),
    };
    if base == 0 {
        return Err("PCI BAR is unassigned");
    }
    Ok(base)
}

fn pci_write_config(bus: u8, device: u8, function: u8, offset: u8, value: u32) {
    let address = 0x8000_0000
        | (u32::from(bus) << 16)
        | (u32::from(device) << 11)
        | (u32::from(function) << 8)
        | u32::from(offset & 0xFC);
    x86_64::instructions::interrupts::without_interrupts(|| unsafe {
        let mut address_port: Port<u32> = Port::new(PCI_CONFIG_ADDRESS);
        let mut data_port: Port<u32> = Port::new(PCI_CONFIG_DATA);
        address_port.write(address);
        data_port.write(value);
    });
}

fn discover_acpi(boot_info: &BootInformation) -> Result<AcpiInfo, &'static str> {
    let root_address = if let Some(rsdp) = boot_info.rsdp_v2_tag() {
        if rsdp.signature().map_err(|_| "invalid RSDP signature")? != "RSD PTR "
            || !rsdp.checksum_is_valid()
        {
            return Err("RSDP v2 checksum or signature is invalid");
        }
        rsdp.xsdt_address() as u64
    } else if let Some(rsdp) = boot_info.rsdp_v1_tag() {
        if rsdp.signature().map_err(|_| "invalid RSDP signature")? != "RSD PTR "
            || !rsdp.checksum_is_valid()
        {
            return Err("RSDP v1 checksum or signature is invalid");
        }
        rsdp.rsdt_address() as u64
    } else {
        return Err("Multiboot information contains no ACPI RSDP");
    };

    let root_header = read_sdt_header(root_address)?;
    let entry_width = match &root_header.signature {
        b"XSDT" => 8,
        b"RSDT" => 4,
        _ => return Err("ACPI root table is neither an XSDT nor an RSDT"),
    };
    verify_sdt_checksum(root_address, root_header.length as usize)?;
    let entries_length = root_header.length as usize - ACPI_HEADER_SIZE;
    if entries_length % entry_width != 0 {
        return Err("ACPI root table has a malformed entry list");
    }

    let entries = table_bytes(root_address + ACPI_HEADER_SIZE as u64, entries_length)?;
    for entry in entries.chunks_exact(entry_width) {
        let table_address = if entry_width == 8 {
            u64::from_le_bytes(entry.try_into().unwrap())
        } else {
            u64::from(u32::from_le_bytes(entry.try_into().unwrap()))
        };
        let header = read_sdt_header(table_address)?;
        if &header.signature == b"APIC" {
            verify_sdt_checksum(table_address, header.length as usize)?;
            let (local_apic_address, io_apics, interrupt_overrides) =
                parse_madt(table_address, header.length as usize)?;
            return Ok(AcpiInfo {
                local_apic_address,
                io_apics,
                interrupt_overrides,
                table_count: entries_length / entry_width,
            });
        }
    }
    Err("ACPI root table contains no MADT")
}

fn parse_madt(
    address: u64,
    length: usize,
) -> Result<(u64, Vec<IoApicInfo>, Vec<InterruptOverride>), &'static str> {
    if length < 44 {
        return Err("ACPI MADT is too short");
    }

    let bytes = table_bytes(address, length)?;
    let mut local_apic_address = u64::from(u32::from_le_bytes(bytes[36..40].try_into().unwrap()));
    let mut io_apics = Vec::new();
    let mut interrupt_overrides = Vec::new();
    let mut offset = 44;
    while offset < length {
        if length - offset < 2 {
            return Err("ACPI MADT contains a truncated entry header");
        }
        let entry_type = bytes[offset];
        let entry_length = usize::from(bytes[offset + 1]);
        if entry_length < 2 || entry_length > length - offset {
            return Err("ACPI MADT contains an invalid entry length");
        }
        let entry = &bytes[offset..offset + entry_length];
        match entry_type {
            1 if entry_length >= 12 => {
                let io_apic_address = u32::from_le_bytes(entry[4..8].try_into().unwrap());
                if io_apic_address % 4096 != 0
                    || u64::from(io_apic_address) + 4096 > MAX_MAPPED_PHYSICAL_ADDRESS
                {
                    return Err("IO APIC address is outside the mapped physical range");
                }
                io_apics.push(IoApicInfo {
                    id: entry[2],
                    address: io_apic_address,
                    global_interrupt_base: u32::from_le_bytes(entry[8..12].try_into().unwrap()),
                });
            }
            5 if entry_length >= 12 => {
                local_apic_address = u64::from_le_bytes(entry[4..12].try_into().unwrap());
            }
            2 if entry_length >= 10 && entry[2] == 0 && entry[3] < 16 => {
                let flags = u16::from_le_bytes(entry[8..10].try_into().unwrap());
                let polarity = flags & 0b11;
                let trigger = (flags >> 2) & 0b11;
                if polarity == 0b10 || trigger == 0b10 {
                    return Err("ACPI MADT contains reserved interrupt override flags");
                }
                interrupt_overrides.push(InterruptOverride {
                    source_irq: entry[3],
                    global_interrupt: u32::from_le_bytes(entry[4..8].try_into().unwrap()),
                    active_low: polarity == 0b11,
                    level_triggered: trigger == 0b11,
                });
            }
            _ => {}
        }
        offset += entry_length;
    }

    if local_apic_address == 0
        || local_apic_address
            .checked_add(4096)
            .map_or(true, |end| end > MAX_MAPPED_PHYSICAL_ADDRESS)
        || local_apic_address % 4096 != 0
    {
        return Err("ACPI MADT contains an invalid local APIC address");
    }
    Ok((local_apic_address, io_apics, interrupt_overrides))
}

fn read_sdt_header(address: u64) -> Result<AcpiSdtHeader, &'static str> {
    if address == 0
        || address
            .checked_add(ACPI_HEADER_SIZE as u64)
            .map_or(true, |end| end > MAX_MAPPED_PHYSICAL_ADDRESS)
    {
        return Err("ACPI table header is outside the mapped physical range");
    }
    let pointer =
        crate::memory::phys_to_virt(x86_64::PhysAddr::new(address)).as_ptr::<AcpiSdtHeader>();
    let header = unsafe { ptr::read_unaligned(pointer) };
    let length = header.length as usize;
    if !(ACPI_HEADER_SIZE..=MAX_ACPI_TABLE_SIZE).contains(&length)
        || address
            .checked_add(length as u64)
            .map_or(true, |end| end > MAX_MAPPED_PHYSICAL_ADDRESS)
    {
        return Err("ACPI table has an invalid length");
    }
    Ok(header)
}

fn verify_sdt_checksum(address: u64, length: usize) -> Result<(), &'static str> {
    let bytes = table_bytes(address, length)?;
    if bytes.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte)) != 0 {
        return Err("ACPI table checksum is invalid");
    }
    Ok(())
}

fn table_bytes(address: u64, length: usize) -> Result<&'static [u8], &'static str> {
    let end = address
        .checked_add(length as u64)
        .ok_or("ACPI table address overflows")?;
    if end > MAX_MAPPED_PHYSICAL_ADDRESS {
        return Err("ACPI table is outside the mapped physical range");
    }
    let pointer = crate::memory::phys_to_virt(x86_64::PhysAddr::new(address)).as_ptr::<u8>();
    Ok(unsafe { core::slice::from_raw_parts(pointer, length) })
}
