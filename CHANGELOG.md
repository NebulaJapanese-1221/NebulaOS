# Changelog

## 0.0.2 (TBD)

### Added
- IO APIC interrupt routing with a legacy PIC fallback and physical memory mapping up to 64 GiB.
- MBR primary-partition parsing and a read-only partition manager.
- A VFS facade used by the file manager.
- Boot-time NebulaFS auto-mount from a bounded MBR primary partition on
  512-byte-sector USB mass storage, when no ATA NebulaFS volume is found.
- xHCI controller bring-up, boot-time USB device enumeration, and boot-protocol
  HID keyboard/mouse input, with root-port hot-plug detection and slot removal.
- USB mass-storage bulk-only transport with SCSI capacity discovery and
  512-byte sector read/write operations.
- Legacy virtio-net PCI support with DMA-backed RX/TX queues, packet counters,
  ARP, IPv4, DNS A lookups, and a minimal TCP/HTTP client.
- A graphical browser with mouse-operated navigation controls, an editable
  address bar, clickable page links, HTTP redirects, basic HTML text/layout,
  image alt text, and inline `display:none` handling.
- An initial x86_64 ELF64 `ET_EXEC` loader with per-segment writable/execute
  permissions and reclaimed user address-space frames on process exit.
- Round-robin task selection and reclamation of terminated task stacks.

### Changed
- Began the 0.0.2 development cycle.

### Removed
- The `doc/` command reference.

### Known limitations
- Non-boot HID devices are not supported. USB auto-mount supports only
  NebulaFS on 512-byte-sector MBR primary partitions; GPT, USB hot-plug mounts,
  and multiple simultaneous filesystem mounts are not supported. Existing ATA
  NebulaFS volumes take precedence.
- Networking requires a transitional legacy virtio-net PCI device and the
  QEMU user-networking profile. DHCP, IPv6, modern virtio-net PCI, and
  configurable DNS are not supported; DNS A queries use QEMU's fixed resolver.
- The browser renders text in a graphical window: no TLS/HTTPS, JavaScript,
  full CSS, image/font decoding, or broad web-standards support.
  Responses are bounded and the TCP implementation is not production-ready.
- ELF loading is limited to 1 MiB `ET_EXEC` images; dynamic linking and user
  process launch from the VFS are not implemented.
- SMP/AP startup is not implemented.
- Scheduling still uses the PIT on a single CPU; per-CPU state and local-APIC
  timer scheduling are not implemented.

### Follow-on implementation milestones
- USB: broader HID support, GPT, hot-plug mounts, and multiple VFS volumes.
- Networking/browser: DHCP, modern virtio, robust TCP, TLS, and a real web
  rendering/runtime stack.
- ELF/processes: storage launch, dynamic linking, stronger syscall isolation,
  and complete process resource cleanup.
- SMP/scheduling: AP startup, per-CPU state, synchronization, and local-APIC
  timer scheduling.

## 0.0.1 (2027-1-1)
Started NebulaOS Project (A fork of ParvaOS)