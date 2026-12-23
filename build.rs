// Build script for NebulaOS kernel

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let target = env::var("TARGET").unwrap_or_default();
    let out_dir = env::var("OUT_DIR").unwrap();
    
    if target.starts_with("x86_64") && target.contains("none") {
        let linker_script = PathBuf::from(&out_dir).join("linker.ld");
        fs::copy("linker.ld", &linker_script).expect("Failed to copy linker script");
        
        println!("cargo:rustc-link-arg=-T{}", linker_script.display());
        println!("cargo:rerun-if-changed=linker.ld");
    }
    
    println!("cargo:rerun-if-changed=build.rs");
}