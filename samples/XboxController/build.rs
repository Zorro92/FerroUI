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

/// The libraries of the desktop that the C and C++ parts may import and the host does not call:
/// OpenGL and GDI of the backend's WGL mode and of Skia's native GL interface, Direct3D 9 of ANGLE's
/// renderer of that version, Uniscribe and the font subsetter, and what ANGLE's debug and system
/// information code links. A library that is not imported is passed over (`/IGNORE:4199`).
const DELAY_LOADED: &[&str] = &[
    "opengl32.dll",
    "gdi32.dll",
    "d3d9.dll",
    "usp10.dll",
    "fontsub.dll",
    "msimg32.dll",
    "comdlg32.dll",
    "dbghelp.dll",
    "dnsapi.dll",
    "setupapi.dll",
];

fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    // The application, and so the theme, is built for Windows only (`main.rs`, Cargo.toml).
    if target_os == "windows" {
        ferroui_build::Build::from_env()
            .type_system(ferroui_build::TypeSystem::Model)
            .theme("WinUITheme")
            .run();
    }
    if target_os == "windows" && target_env == "msvc" {
        println!("cargo:rustc-link-arg-bins=/APPCONTAINER");
        for library in DELAY_LOADED {
            println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{library}");
        }
        println!("cargo:rustc-link-arg-bins=/IGNORE:4199");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
}
