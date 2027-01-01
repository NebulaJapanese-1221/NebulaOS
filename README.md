# NebulaOS *(v. 0.0.1)*


**NebulaOS** is an operating system written from scratch in Rust by NebulaJapanese-1221. It is capable of running on 64-bit x86 computers with GRUB and has been tested in QEMU as a virtual machine emulator.
It is a fork of ParvaOS by Francesco Giannice

## Features

- GRUB/Multiboot2 RGB framebuffer desktop with a Start menu, app icons, and double-buffered rendering
- Settings sidebar with Overview, Display, Input, and About pages and a draggable scrollbar
- IRQ-safe PS/2 input queues and mouse-state snapshots
- Multiboot2-backed physical frame allocation with reserved kernel and boot memory
- PIT-driven round-robin task scheduling, ring-3 program address spaces, and `int 0x80` yield/exit calls
- ACPI/MADT and PCI discovery with local APIC and PCI driver interfaces

The current interrupt routing remains on the legacy PIC while the APIC
interfaces are brought online. x2APIC and physical memory above 4 GiB are not
supported yet.

## Documentation

Documentation is available in [doc](doc/Commands.md)/ folder

## How to run NebulaOS?

To use NebulaOS, download the `NebulaOS.iso` file from the releases and boot it from GRUB or in a virtual machine.

If you don't want to just download the image file and you'd like to compile everything from scratch, see the section below...

## How to compile NebulaOS' code?

As I said you can just download the release image file of the operating system. But if otherwise you want to compile the whole project on your local machine, follow these instructions:

### 1. Install system dependencies

NebulaOS requires GRUB and QEMU and NASM to build and run ISO images. Install them on your distribution:

**Arch Linux:**
```bash
sudo pacman -S grub qemu-full nasm
```

**Fedora:**
```bash
sudo dnf install grub2-tools qemu nasm
```

**Debian / Ubuntu:**
```bash
sudo apt install grub-pc-bin nasm grub-common qemu-system-x86
```

### 2. Install Rust:

Rust is required to compile NebulaOS. You can download it from [rust-lang.org](https://www.rust-lang.org/).

### 3. Clone the repo:

```bash
git clone https://github.com/NebulaJapanese-1221/NebulaOS.git
cd NebulaOS
```

### 4. Install the nightly Rust toolchain

The kernel uses nightly Rust features. Install the required toolchain with:
```
make setup
```

### 5. Build the bootable ISO:

Build the kernel and create a GRUB/Multiboot2 ISO with:
```
make image
```

### 6. Run NebulaOS:

Once the ISO image is created, run it in QEMU with:

```
make run
```

GRUB selects the available framebuffer mode automatically; NebulaOS currently supports 24-bit and 32-bit RGB modes.

## Version

The current latest version of NebulaOS is **0.0.1**

## Acknowledgments:
* A special thanks to Phil-Opp's [blog](https://os.phil-opp.com/) 
* NebulaOS is a fork of ParvaOS, developed by gianndev (https://github.com/gianndev).
## License

This project is licensed under the terms of the GNU General Public License v3.0 only (GPL-3.0-only).  
See the [LICENSE](./LICENSE) file for details.
