//! Link the measurement executable for an app container.
mod uwp_link;

fn main() {
    println!("cargo:rerun-if-changed=uwp_link.rs");
    uwp_link::configure();
}
