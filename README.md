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
```

The kernel requests an 800x600 RGB framebuffer, enters long mode with a 4 GiB identity map, and parses the Multiboot2 memory map and framebuffer tags. It has a first-fit page-frame allocator that skips the kernel, boot information, and framebuffer, plus a small framebuffer renderer with a built-in 5x7 bitmap font and status panel. Serial milestones are printed in the terminal; the graphics output appears in the QEMU display.

The framebuffer path currently supports 24-bit and 32-bit RGB modes whose memory is below 4 GiB. Virtual-memory management, interrupt handling, input, and userspace are not implemented yet.
