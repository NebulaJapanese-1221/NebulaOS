# NebulaOS

NebulaOS is an x86_64 hobby operating system. NASM handles the Multiboot2 entry and CPU mode transition; the kernel is written in Rust.

## Requirements

- Rust nightly with the `x86_64-unknown-none` target
- NASM, GRUB utilities, and xorriso
- QEMU for running the image

## Build and run

## Installing Requirements

For Debian/Ubuntu:
- sudo apt update
- sudo apt install nasm xorriso qemu-system-x86

For Fedora:
- sudo dnf install nasm xorriso qemu-system-x86

For Arch Linux:
- sudo pacman -S nasm xorriso qemu

## Build and run

rustup target add x86_64-unknown-none
make
make check
make run
``