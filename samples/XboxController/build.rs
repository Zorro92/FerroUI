//! The build of the Xbox sample.
//!
//! * For the Windows target, the units of the WinUI theme the sample needs (docs/xaml-themes.md, section 3): the build reads
//!   the sources of the crate, finds the controls its builders make, and writes the table `main.rs`
//!   constructs the theme with.
//! * For the Windows target, the link of the executable as a UWP application
//!   (docs/porting/uwp-xbox.md, section 5): marked for an app container (`/APPCONTAINER`, which
//!   the certification kit checks), and with the libraries of the desktop that the prebuilt and the
//!   compiled C++ parts import but the UWP host never calls loaded on first use (`/DELAYLOAD`)
//!   rather than when the process starts, so that a library the console does not have stops the
//!   process only if it is called. The import audit of the workflow lists what is imported, and
//!   which imports are delayed.

fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    // The application, and so the theme, is built for Windows only (`main.rs`, Cargo.toml).
    if target_os == "windows" {
        ferroui_build::Build::from_env()
            .type_system(ferroui_build::TypeSystem::Model)
            .theme("WinUITheme")
            .run();
    }
    println!("cargo:rerun-if-changed=uwp_link.rs");
    uwp_link::configure();
}

mod uwp_link;
