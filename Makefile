# When type 'make' it will automatically run 'all'
.DEFAULT_GOAL := all

# Final target to run everything
all: clean image run

.PHONY: setup clean image run
.EXPORT_ALL_VARIABLES:

target = x86_64-nebula_os
lib = target/$(target)/release/libnebula_os.a
iso = NebulaOS.iso

$(iso):
	cargo +nightly -Z unstable-options -Z json-target-spec build --release --target $(target).json
	nasm -f elf64 nebula_os/src/arch/boot.asm -o boot.o
	ar x $(lib)
	ld -T nebula_os/src/arch/linker.ld -o kernel.elf boot.o *.o
	mkdir -p iso/boot/grub
	cp kernel.elf iso/boot/grub/nebula_os.bin
	cp grub/grub.cfg iso/boot/grub/grub.cfg
	grub2-mkrescue -o $(iso) iso/

image: $(iso)

opts = -m 32 -cpu max -cdrom $(iso)

run:
	qemu-system-x86_64 $(opts)

clean:
	rm -f $(iso) NebulaOS-grub.iso NebulaOS.img NebulaOS.bin multiboot2_header.bin kernel.elf boot.o *.o iso/boot/grub/nebula_os.bin

setup:
	rustup default stable
	cargo install bootloader
	rustup install nightly
	rustup default nightly
