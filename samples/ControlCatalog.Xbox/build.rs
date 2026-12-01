//! Link the catalog as a UWP application. The package uses ANGLE over D3D11
//! and shares the controller sample's delay-load list.

fn main() {
    println!("cargo:rerun-if-changed=../XboxController/uwp_link.rs");
    uwp_link::configure();
}

#[path = "../XboxController/uwp_link.rs"]
mod uwp_link;
