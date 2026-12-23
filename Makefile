# NebulaOS Build System

TARGET = x86_64-nebulaos.json
KERNEL = target/$(TARGET)/debug/nebulaos
ISO = nebulaos.iso

.PHONY: all build run iso clean

all: build

build:
	cargo build --target $(TARGET)

run: build
	qemu-system-x86_64 -drive format=raw,file=$(KERNEL) -serial stdio -display none

iso: build
	mkdir -p iso/boot/grub
	cp $(KERNEL) iso/boot/kernel.bin
	cp grub.cfg iso/boot/grub/grub.cfg
	grub-mkrescue -o $(ISO) iso
	rm -rf iso

clean:
	cargo clean
	rm -f $(ISO)

debug: build
	qemu-system-x86_64 -drive format=raw,file=$(KERNEL) -serial stdio -display none -s -S

test:
	cargo test --target $(TARGET)

install-rust:
	rustup component add rust-src llvm-tools-preview
	rustup target add x86_64-unknown-none
	cargo install bootimage

.PHONY: all build run iso clean debug test install-rust