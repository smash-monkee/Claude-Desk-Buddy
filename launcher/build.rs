use std::{env, process::Command};
// Gives the exe its icon.
fn main() {
    let obj = format!("{}/icon.o", env::var("OUT_DIR").unwrap());
    assert!(Command::new("windres").args(["icon.rc", "-O", "coff", "-o", &obj]).status().unwrap().success());
    println!("cargo:rustc-link-arg-bins={obj}");
    println!("cargo:rerun-if-changed=icon.rc");
}
