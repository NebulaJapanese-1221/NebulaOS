.DEFAULT_GOAL := all

target := x86_64-nebula_os
lib := target/$(target)/release/libnebula_os.a
iso := NebulaOS.iso
build_dir := build
iso_root := $(build_dir)/iso
grub_file ?= $(shell command -v grub2-file 2>/dev/null || command -v grub-file 2>/dev/null)
grub_mkrescue ?= $(shell command -v grub2-mkrescue 2>/dev/null || command -v grub-mkrescue 2>/dev/null)

.PHONY: all build image run clean setup

all: run

build:
	cargo +nightly -Z unstable-options -Z json-target-spec build --release --target $(target).json
	mkdir -p $(build_dir)
	nasm -f elf64 nebula_os/src/arch/boot.asm -o $(build_dir)/boot.o
	ld -T nebula_os/src/arch/linker.ld -o $(build_dir)/nebula_os.elf $(build_dir)/boot.o $(lib)
	@test -n "$(grub_file)" || { echo "error: grub-file (or grub2-file) is required" >&2; exit 1; }
	$(grub_file) --is-x86-multiboot2 $(build_dir)/nebula_os.elf

image: build
	mkdir -p $(iso_root)/boot/grub
	cp build/nebula_os.elf $(iso_root)/boot/grub/nebula_os.elf
	cp grub/grub.cfg $(iso_root)/boot/grub/grub.cfg
	@test -n "$(grub_mkrescue)" || { echo "error: grub-mkrescue (or grub2-mkrescue) is required" >&2; exit 1; }
	$(grub_mkrescue) -o $(iso) $(iso_root)

run: image
	qemu-system-x86_64 -m 512 -cdrom $(iso) -vga std

clean:
	rm -rf $(build_dir)
	rm -f $(iso)

setup:
	rustup toolchain install nightly
