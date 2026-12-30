# When type 'make' it will automatically run 'all'
.DEFAULT_GOAL := all

# Final target to run everything
all: clean image run

.PHONY: setup clean image run
.EXPORT_ALL_VARIABLES:

bin = target/release/nebula_os
img = NebulaOS.img

$(img):
	qemu-img create $(img) 32M

image: $(img)
	touch nebula_os/src/lib.rs
	cargo rustc --release -p nebula_os --bin nebula_os -- -C link-arg=-nostartfiles
	dd conv=notrunc if=$(bin) of=$(img)

opts = -m 32 -cpu max -hda $(img)

run:
	qemu-system-x86_64 $(opts)

grub:
	grub-mkrescue --target=i386-pc --sqp --debug --compress --drive-directory=. --image-directory=. grub/ target/x86_64-nebula_os/release/nebula_os.bin NebulaOS-grub.img

clean:
	rm $(img)

setup:
	rustup default stable
	cargo install bootloader
	rustup install nightly
	rustup default nightly