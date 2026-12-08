# NebulaOS - A hobby operating system
# Copyright (C) 2026 NebulaJapanese-1221 <nebulajapanese@gmail.com>
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU General Public License for more details.
#
# You should have received a copy of the GNU General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.

BUILD_DIR := target
KERNEL := $(BUILD_DIR)/x86_64-unknown-none/release/nebulaos
ISO_ROOT := $(BUILD_DIR)/iso
ISO := $(BUILD_DIR)/nebulaos.iso
KERNEL_SOURCES := $(wildcard src/kernel/*.rs src/kernel/memory/*.rs)
DRIVER_SOURCES := $(wildcard src/drivers/*.rs)
USERSPACE_SOURCES := $(wildcard src/userspace/*.rs src/userspace/apps/*.rs src/userspace/desktop/*.rs)

# Detect GRUB command (grub-mkrescue on Debian/Ubuntu, grub2-mkrescue on Fedora/RHEL)
GRUB_MKRESCUE := $(shell which grub-mkrescue 2>/dev/null || which grub2-mkrescue 2>/dev/null)

.PHONY: all kernel iso check run clean

all: iso

kernel: $(KERNEL)

$(KERNEL): src/kernel/main.rs $(KERNEL_SOURCES) $(DRIVER_SOURCES) $(USERSPACE_SOURCES) src/boot/boot.asm Cargo.toml build.rs linker.ld
	cargo rustc --release --target x86_64-unknown-none -- -C relocation-model=static

iso: $(ISO)

$(ISO): $(KERNEL) grub/grub.cfg
	@if [ -z "$(GRUB_MKRESCUE)" ]; then \
		echo "Error: grub-mkrescue or grub2-mkrescue not found in PATH"; \
		exit 1; \
	fi
	mkdir -p $(ISO_ROOT)/boot/grub
	cp $(KERNEL) $(ISO_ROOT)/boot/nebulaos
	cp grub/grub.cfg $(ISO_ROOT)/boot/grub/grub.cfg
	$(GRUB_MKRESCUE) -o $@ $(ISO_ROOT)

check: $(KERNEL)
	grub-file --is-x86-multiboot2 $(KERNEL)

run: $(ISO)
	qemu-system-x86_64 -cdrom $(ISO) -serial stdio -display gtk -no-reboot -no-shutdown

clean:
	cargo clean
