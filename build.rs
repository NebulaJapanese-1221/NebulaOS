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