BUILD_DIR := target
KERNEL := $(BUILD_DIR)/x86_64-unknown-none/release/nebulaos
ISO_ROOT := $(BUILD_DIR)/iso
ISO := $(BUILD_DIR)/nebulaos.iso

.PHONY: all kernel iso check run clean

all: iso

$(BUILD_DIR)/boot.o: src/boot.asm
	mkdir -p $(BUILD_DIR)
	nasm -f elf64 $< -o $@

kernel: $(KERNEL)

$(KERNEL): $(BUILD_DIR)/boot.o src/main.rs Cargo.toml linker.ld
	cargo rustc --release --target x86_64-unknown-none -- -C relocation-model=static -C link-arg=$(BUILD_DIR)/boot.o -C link-arg=-Tlinker.ld

iso: $(ISO)

$(ISO): $(KERNEL) grub/grub.cfg
	mkdir -p $(ISO_ROOT)/boot/grub
	cp $(KERNEL) $(ISO_ROOT)/boot/nebulaos
	cp grub/grub.cfg $(ISO_ROOT)/boot/grub/grub.cfg
	grub-mkrescue -o $@ $(ISO_ROOT)

check: $(KERNEL)
	grub-file --is-x86-multiboot2 $(KERNEL)

run: $(ISO)
	qemu-system-x86_64 -cdrom $(ISO) -serial stdio -display none -no-reboot -no-shutdown

clean:
	cargo clean
