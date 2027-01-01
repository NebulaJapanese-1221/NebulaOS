# Changelog

## 0.0.2 (TBD)

### Added
- IO APIC interrupt routing with a legacy PIC fallback and physical memory mapping up to 64 GiB.
- MBR primary-partition parsing and a read-only partition manager.
- A VFS facade used by the file manager.
- Initial xHCI controller bring-up and USB root-port connection detection.

### Changed
- Began the 0.0.2 development cycle.

### Removed
- The `doc/` command reference.

### Known limitations
- USB device enumeration, USB keyboard/mouse input, USB mass storage, partition-backed filesystem mounting, browser, ELF userspace, and SMP scheduling are not implemented yet.

## 0.0.1 (2027-1-1)
Started NebulaOS Project (A fork of ParvaOS)