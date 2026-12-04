BUILD_DIR := target
KERNEL := $(BUILD_DIR)/x86_64-unknown-none/release/nebulaos
ISO_ROOT := $(BUILD_DIR)/iso
ISO := $(BUILD_DIR)/nebulaos.iso
KERNEL_SOURCES := $(wildcard src/kernel/*.rs src/kernel/memory/*.rs)
DRIVER_SOURCES := $(wildcard src/drivers/*.rs)
USERSPACE_SOURCES := $(wildcard src/userspace/*.rs src/userspace/apps/*.rs src/userspace/desktop/*.rs)

.PHONY: all kernel iso check run clean

all: iso

kernel: $(KERNEL)

$(KERNEL): src/kernel/main.rs $(KERNEL_SOURCES) $(DRIVER_SOURCES) $(USERSPACE_SOURCES) src/boot/boot.asm Cargo.toml build.rs linker.ld
	cargo rustc --release --target x86_64-unknown-none -- -C relocation-model=static

iso: $(ISO)

$(ISO): $(KERNEL) grub/grub.cfg
	mkdir -p $(ISO_ROOT)/boot/grub
	cp $(KERNEL) $(ISO_ROOT)/boot/nebulaos
	cp grub/grub.cfg $(ISO_ROOT)/boot/grub/grub.cfg
	grub-mkrescue -o $@ $(ISO_ROOT)

check: $(KERNEL)
	grub-file --is-x86-multiboot2 $(KERNEL)

run: $(ISO)
	qemu-system-x86_64 -cdrom $(ISO) -serial stdio -display gtk -no-reboot -no-shutdown

clean:
	cargo clean
