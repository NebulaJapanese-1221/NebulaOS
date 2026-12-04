# NebulaOS

NebulaOS is an x86_64 hobby operating system. NASM handles the Multiboot2 entry and CPU mode transition; the kernel is written in Rust.

## Requirements

- Rust nightly with the `x86_64-unknown-none` target
- NASM, GRUB utilities, and xorriso
- QEMU for running the image

## Build and run

```sh
rustup target add x86_64-unknown-none
make
make check
make run
``