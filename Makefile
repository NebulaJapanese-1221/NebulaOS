# When type 'make' it will automatically run 'all'
.DEFAULT_GOAL := all

# Final target to run everything
all: clean image run

.PHONY: setup clean image run
.EXPORT_ALL_VARIABLES:

bin = target/x86_64-nebula_os/release/nebula_os
iso = NebulaOS.iso

$(iso):
	RUSTFLAGS="-C link-arg=-nostartfiles" cargo build --release --target x86_64-nebula_os.json -Zjson-target-spec
	cp $(bin) grub/nebula_os.bin
	grub2-mkrescue -o $(iso) grub/

image: $(iso)

opts = -m 32 -cpu max -cdrom $(iso)

run:
	qemu-system-x86_64 $(opts)

grub:
	grub2-mkrescue --target=i386-pc -o NebulaOS-grub.iso grub/

clean:
	rm -f $(iso) NebulaOS-grub.iso NebulaOS.img NebulaOS.bin multiboot2_header.bin

setup:
	rustup default stable
	cargo install bootloader
	rustup install nightly
	rustup default nightly
