# NebulaOS

NebulaOS is an x86_64 hobby operating system. NASM handles the Multiboot2 entry and CPU mode transition; the kernel is written in Rust.

## License

This program is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version.

This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the GNU General Public License for more details.

You should have received a copy of the GNU General Public License along with this program. If not, see <https://www.gnu.org/licenses/>.

## Requirements

- Rust nightly with the `x86_64-unknown-none` target (install via `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`)
- NASM, GRUB utilities (grub-mkrescue, grub-file), and xorriso
- QEMU for running the image

## Build and run

## Installing Requirements

For Debian/Ubuntu:
- sudo apt update
- sudo apt install nasm grub-common xorriso qemu-system-x86

For Fedora:
- sudo dnf install nasm grub2-tools xorriso qemu-system-x86 grub2-pc-modules

For Arch Linux:
- sudo pacman -S nasm grub xorriso qemu

## Build and run

rustup target add x86_64-unknown-none
make
make check
make run
``