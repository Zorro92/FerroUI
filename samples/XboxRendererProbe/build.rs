//! Links the probe as a UWP application and generates the interfaces of `interop.idl`.

mod uwp_link;

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=uwp_link.rs");
    println!("cargo:rerun-if-changed=interop.idl");
    uwp_link::configure();

    let source = std::fs::read_to_string("interop.idl").expect("interop.idl");
    let parsed =
        microcom_codegen::parse(&source).unwrap_or_else(|error| panic!("interop.idl:{error}"));
    let bindings = microcom_codegen::rust::generate(&parsed, &Default::default())
        .unwrap_or_else(|error| panic!("interop.idl: {error}"));
    let folder = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(folder.join("interop.rs"), bindings).expect("interop.rs");
}
