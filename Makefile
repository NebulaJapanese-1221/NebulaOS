# When type 'make' it will automatically run 'all'
.DEFAULT_GOAL := all

# Final target to run everything
all: clean build run

.PHONY: setup clean build run
.EXPORT_ALL_VARIABLES:

target = x86_64-nebula_os
lib = target/$(target)/release/libnebula_os.a
iso = NebulaOS.iso

build:
	cargo +nightly -Z unstable-options -Z json-target-spec build --release --target $(target).json
	# Build STAGE 1 boot sector (512 bytes)
	nasm -f bin nebula_os/src/arch/stage1.asm -o stage1.bin
	# Build STAGE 2 as ELF object (loaded at 0x7E00)
	nasm -f elf64 nebula_os/src/arch/stage2.asm -o stage2.o
	# Extract object files from static library
	ar x $(lib)
	# Link STAGE 2 + Kernel together
	ld -T nebula_os/src/arch/linker.ld -o stage2.elf stage2.o $$(ls *.o | grep -v 'stage2\.o')
	objcopy -O binary stage2.elf stage2_kernel.bin
	# Combine: STAGE 1 + STAGE 2 + Kernel
	cat stage1.bin stage2_kernel.bin > boot_image.bin
	# Pad to floppy size (1.44MB)
	dd if=/dev/zero of=boot_image.bin bs=512 count=2880 2>/dev/null
	# Create ISO with no-emulation boot (load enough sectors for stage1+stage2+kernel)
	mkdir -p iso/boot
	cp boot_image.bin iso/boot/
	xorriso -as mkisofs -o $(iso) -b boot/boot_image.bin -no-emul-boot -boot-load-size 256 -boot-info-table iso/ 2>/dev/null || grub2-mkrescue -o $(iso) iso/ 2>/dev/null || true

run: $(iso)
	qemu-system-x86_64 -m 512 -cdrom $(iso) -vga std

clean:
	rm -f *.iso stage1.bin stage2.o stage2.elf stage2_kernel.bin boot_image.bin kernel.elf *.o

setup:
	rustup default stable
	cargo install bootloader
	rustup install nightly
	rustup default nightly
