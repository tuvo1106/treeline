//! Puts the icon into the program file, where Explorer and shortcuts find it
//! (ADR-0006).

use std::env;

fn main() {
    println!("cargo:rerun-if-changed=assets/treeline.res");
    // The Microsoft linker takes a compiled resource file as it is.
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let folder = env::var("CARGO_MANIFEST_DIR").expect("set by Cargo");
        println!("cargo:rustc-link-arg-bins={folder}/assets/treeline.res");
    }
}
