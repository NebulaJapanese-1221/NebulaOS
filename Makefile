# When type 'make' it will automatically run 'all'
.DEFAULT_GOAL := all

# Final target to run everything
all: clean image run

.PHONY: setup clean image run
.EXPORT_ALL_VARIABLES:

bin = target/x86_64-nebula_os/release/bootimage-nebula_os.bin
img = NebulaOS.img

$(img):
	qemu-img create $(img) 32M

image: $(img)
	touch nebula_os/src/lib.rs
	cargo bootimage --release
	dd conv=notrunc if=$(bin) of=$(img)

opts = -m 32 -cpu max -hda $(img)

run:
	qemu-system-x86_64 $(opts)

clean:
	rm $(img)

setup:
	rustup default stable
	cargo install bootloader
	rustup install nightly
	rustup default nightly