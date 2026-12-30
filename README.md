# NebulaOS *(v. 0.0.1)*


**NebulaOS** is an operating system written from scratch in Rust by NebulaJapanese-1221. It is capable of running on all 64-bit x86 architecture computers with BIOS and has been found to run on QEMU as a virtual machine emulator.
It is a fork of ParvaOS by Francesco Giannice

## Features

- x86 CPU support (64 bit)
- VGA Text Mode
- Serial output
- CPU exceptions management
- Paging
- Heap allocation
- Basic shell
- Time management (PIT-based system)
- Driver ATA PIO Mode (Programmed Input/Output)
- Custom File System ([NebulaFS](doc/NebulaFS.md))
- Ability to save files on disk
- Graphical User Interface (GUI)

## Documentation

Documentation is available in [doc](doc/Commands.md)/ folder

## How to run NebulaOS?

To use NebulaOS you can just download the `NebulaOS.img` file from the release section in GitHub, and then use it on real hardware or just on a virtual machine (I've tested that on QEMU everything works).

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

### 4. Install the needed crates

To build the image of the operating system there are some stuff you need to have installed. Just type the following command (it uses the makefile) for a complete setup:
```
make setup
```

### 5. Compile the Rust code:

To build the ISO image of the operating system you can use the Makefile just typing
```
make image
```

### 6. Run NebulaOS:

Once the ISO image is created, you can run it with QEMU typing in the terminal

```
make run
```

## Version

The current latest version of NebulaOS is **0.0.1**

## Acknowledgments:
* A special thanks to Phil-Opp's [blog](https://os.phil-opp.com/) 
* NebulaOS is a fork of ParvaOS, developed by gianndev (https://github.com/gianndev).
## License

This project is licensed under the terms of the GNU General Public License v3.0 only (GPL-3.0-only).  
See the [LICENSE](./LICENSE) file for details.
