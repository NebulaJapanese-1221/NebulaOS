# NebulaOS

A hobby operating system written in Rust.

## Building

### Prerequisites

- Rust nightly toolchain
- `rust-src` component
- `llvm-tools-preview` component
- `x86_64-unknown-none` target
- `bootimage` tool
- QEMU for testing

### Setup

```bash
rustup default nightly
rustup component add rust-src llvm-tools-preview
rustup target add x86_64-unknown-none
cargo install bootimage
```

### Build and Run

```bash
# Build the kernel
make build

# Run in QEMU
make run

# Build ISO image
make iso

# Run ISO in QEMU
qemu-system-x86_64 -cdrom nebulaos.iso
```

## Project Structure

```
src/
├── kernel/          # Kernel core
│   ├── main.rs      # Entry point
│   ├── gdt.rs       # Global Descriptor Table
│   ├── interrupts.rs # IDT and PIC
│   ├── memory.rs    # Memory management
│   ├── serial.rs    # Serial port driver
│   ├── vga_buffer.rs # VGA text mode
│   └── task.rs      # Task scheduler
├── memory/          # Memory allocators
├── drivers/         # Device drivers
├── arch/            # Architecture-specific code
└── lib/             # Common library code
```

## License

GPL-3.0-or-later