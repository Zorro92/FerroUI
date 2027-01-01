//! Runs the cases that need no `CoreWindow` in a desktop window, on Windows or Wine with a
//! graphics driver: `cargo test -- --ignored --test-threads=1`.

use crate::pixels::Pixels;
use crate::results::Result;
use crate::stage::{Stage, Window};
use crate::{angle, d3d11, d3d12, direct2d, progpu, progpu_shapes, shader_compiler, wgpu_dx12};
use serde_json::{json, Value};

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateWindowExW(
        extended_style: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: isize,
        menu: isize,
        instance: isize,
        parameter: isize,
    ) -> isize;
    fn DestroyWindow(window: isize) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: isize, model: u32) -> i32;
}

const SIZE: (u32, u32) = (1280, 720);

/// Runs a case in a new window and prints what it measured.
fn run(name: &str, case: impl FnOnce(&Stage, &mut Value) -> Result) -> Result {
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let (width, height) = (SIZE.0 as i32, SIZE.1 as i32);
    // SAFETY: a class of the system and terminated names; WS_POPUP | WS_VISIBLE.
    let window = unsafe {
        CoInitializeEx(0, 2);
        CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0x9000_0000,
            0,
            0,
            width,
            height,
            0,
            0,
            0,
            0,
        )
    };
    assert_ne!(window, 0, "a window");
    let step = |call: &str| println!("{name}: {call}");
    let stage = Stage {
        window: Window::Handle(window),
        size: SIZE,
        pump: &|| Ok(()),
        step: &step,
    };
    let mut values = json!({});
    let result = case(&stage, &mut values);
    println!("{name}: {result:?}\n{values:#}");
    // SAFETY: the window made above.
    unsafe { DestroyWindow(window) };
    result
}

#[test]
#[ignore = "needs a graphics driver"]
fn d3d11_presents_and_reads_back() {
    run("d3d11_levels", |stage, values| {
        d3d11::check_level("10_1", stage, values)
    })
    .expect("d3d11_levels");
    run("swapchain_d3d11", d3d11::present_to_window).expect("swapchain_d3d11");
}

#[test]
#[ignore = "needs a graphics driver"]
fn d3d12_presents_and_reads_back() {
    run("d3d12_device", |stage, values| {
        d3d12::check_level(d3d12::LEVELS[0].1, stage, values)
    })
    .expect("d3d12_device");
    run("swapchain_d3d12", d3d12::present_to_window).expect("swapchain_d3d12");
}

#[test]
#[ignore = "needs d3dcompiler_47.dll"]
fn shaders_compile() {
    run("shader_compiler", shader_compiler::check).expect("shader_compiler");
}

#[test]
#[ignore = "needs a graphics driver"]
fn direct2d_draws() {
    run("direct2d", |stage, values| {
        direct2d::run("11_0", stage, values)
    })
    .expect("direct2d");
}

#[test]
#[ignore = "needs a graphics driver"]
fn angle_draws() {
    run("angle", |stage, values| angle::run("11_0", stage, values)).expect("angle 11_0");
}

#[test]
#[ignore = "needs a graphics driver"]
fn angle_draws_at_low_levels() {
    for level in ["9_3", "10_0", "10_1"] {
        run("angle", |stage, values| angle::run(level, stage, values)).expect(level);
    }
}

#[test]
#[ignore = "needs a graphics driver"]
fn wgpu_draws_offscreen() {
    run("wgpu_dx12", wgpu_dx12::run_offscreen).expect("wgpu_dx12");
}

#[test]
#[ignore = "needs a graphics driver"]
fn progpu_rust_draws() {
    run("progpu_rust", progpu::run_rust).expect("progpu_rust");
}

#[test]
#[ignore = "needs a graphics driver"]
fn progpu_native_draws() {
    run("progpu_native", progpu::run_native).expect("progpu_native");
}

/// Skia on the processor draws what the check of the picture looks for.
#[test]
#[ignore = "needs a graphics driver"]
fn progpu_rust_draws_every_shape() {
    for &shape in progpu_shapes::SHAPES {
        run(shape, |stage, values| {
            progpu_shapes::run_rust(shape, stage, values)
        })
        .expect(shape);
    }
}

#[test]
#[ignore = "needs a graphics driver"]
fn progpu_native_draws_every_shape() {
    for &shape in progpu_shapes::SHAPES {
        run(shape, |stage, values| {
            progpu_shapes::run_native(shape, stage, values)
        })
        .expect(shape);
    }
}

#[test]
fn skia_draws_the_picture_the_check_expects() {
    let picture = crate::pixels::Picture::gradient(SIZE.0, SIZE.1, true);
    let information = skia_safe::ImageInfo::new(
        (SIZE.0 as i32, SIZE.1 as i32),
        skia_safe::ColorType::RGBA8888,
        skia_safe::AlphaType::Premul,
        None,
    );
    let mut surface = skia_safe::surfaces::raster(&information, None, None).expect("a surface");
    let typeface = crate::skia_picture::typeface().expect("the font");
    crate::skia_picture::draw(surface.canvas(), &picture, &typeface).expect("the picture");
    let mut bytes = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    assert!(surface.read_pixels(&information, &mut bytes, SIZE.0 as usize * 4, (0, 0)));
    let pixels = Pixels::from_rows(&bytes, SIZE.0 as usize * 4, SIZE, false);
    picture.check(&pixels, &mut json!({})).expect("every part");
}
