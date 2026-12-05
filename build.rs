// NebulaOS - A hobby operating system
// Copyright (C) 2026 NebulaJapanese-1221 <nebulajapanese@gmail.com>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("build output directory"));
    let source = root.join("src/boot/boot.asm");
    let object = output.join("boot.o");
    let status = Command::new("nasm")
        .current_dir(&root)
        .args(["-f", "elf64"])
        .arg(&source)
        .arg("-o")
        .arg(&object)
        .status()
        .expect("failed to run NASM");
    assert!(status.success(), "NASM failed to assemble the boot entry");

    println!("cargo:rerun-if-changed={}", source.display());
    println!("cargo:rerun-if-changed={}", root.join("linker.ld").display());
    println!("cargo:rustc-link-arg={}", object.display());
    println!("cargo:rustc-link-arg=-T{}", root.join("linker.ld").display());
}