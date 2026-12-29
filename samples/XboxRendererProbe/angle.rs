//! ANGLE on a Direct3D 11 device of one feature level, drawn to with Skia Ganesh.

use crate::d3d11::{self, Device};
use crate::dxgi;
use crate::pixels::Picture;
use crate::results::{Failure, Result};
use crate::skia_picture;
use crate::stage::{Stage, FRAMES};
use ferroui_microcom::Interface;
use ferroui_opengl::egl::{egl_consts::*, EglInterface};
use ferroui_win32::direct_x::{ID3D11Device, ID3D11Texture2D, IDXGISwapChain1};
use ferroui_win32::open_gl::angle::Win32AngleEglInterface;
use serde_json::{json, Value};
use skia_safe::gpu::{self, gl::FramebufferInfo, SurfaceOrigin};
use skia_safe::ColorType;
use std::ffi::{c_void, CStr};
use std::time::Instant;

const EGL_VERSION: i32 = 0x3054;
const GL_VENDOR: u32 = 0x1F00;
const GL_RENDERER: u32 = 0x1F01;
const GL_VERSION: u32 = 0x1F02;
const GL_SHADING_LANGUAGE_VERSION: u32 = 0x8B8C;
const GL_MAX_TEXTURE_SIZE: u32 = 0x0D33;
const GL_RGBA8: u32 = 0x8058;

/// Draws with ANGLE on a device of one feature level.
pub fn run(level: &str, stage: &Stage, values: &mut Value) -> Result {
    stage.step("D3D11CreateDevice");
    let device = Device::create(&[d3d11::level(level)])?;
    values["device"] = device.describe();
    let result = run_on_device(stage, &device, values);
    device.context()?.clear_state_and_flush();
    result
}

fn run_on_device(stage: &Stage, device: &Device, values: &mut Value) -> Result {
    let display = Display::new(stage, &device.object)?;
    values["egl_version"] = json!(display.egl().query_string(display.handle, EGL_VERSION));
    let context = Context::new(stage, &display, values)?;
    context.describe(values);
    let chain = dxgi::window_chain(&*device.factory()?, &device.object, stage)?;
    let surface = Surface::new(stage, &context, &chain)?;
    let result = draw_frames(stage, &context, device, &chain, values);
    drop(surface);
    result
}

fn draw_frames(
    stage: &Stage,
    context: &Context,
    device: &Device,
    chain: &IDXGISwapChain1,
    values: &mut Value,
) -> Result {
    let (width, height) = stage.size;
    let picture = Picture::gradient(width, height, true);
    stage.step("GrGLMakeAssembledInterface and GrDirectContext::MakeGL");
    let interface = gpu::gl::Interface::new_load_with_cstr(|name| context.display.entry(name))
        .ok_or_else(|| Failure::new("Skia made no GL interface"))?;
    let mut ganesh = gpu::direct_contexts::make_gl(interface, None)
        .ok_or_else(|| Failure::new("Skia made no Ganesh context"))?;
    let framebuffer = FramebufferInfo {
        fboid: 0,
        format: GL_RGBA8,
        ..Default::default()
    };
    let target =
        gpu::backend_render_targets::make_gl((width as i32, height as i32), 0, 0, framebuffer);
    // The first row of a buffer ANGLE wraps is the top of the picture, as in Direct3D.
    let origin = SurfaceOrigin::TopLeft;
    let mut surface = gpu::surfaces::wrap_backend_render_target(
        &mut ganesh,
        &target,
        origin,
        ColorType::RGBA8888,
        None,
        None,
    )
    .ok_or_else(|| Failure::new("Skia did not wrap the EGL surface"))?;
    let typeface = skia_picture::typeface()?;
    stage.step("Skia Ganesh frames and IDXGISwapChain::Present");
    let start = Instant::now();
    for frame in 1..=FRAMES {
        skia_picture::draw(surface.canvas(), &picture, &typeface)?;
        ganesh.flush_and_submit();
        context.check_gl("Skia Ganesh draw")?;
        if frame == 1 {
            values["first_frame_ms"] = json!(start.elapsed().as_secs_f64() * 1000.0);
        }
        if frame == FRAMES {
            stage.step("Readback of the back buffer");
            context.finish()?;
            let buffer = dxgi::buffer::<ID3D11Texture2D>(chain, 0)?;
            picture.check(&device.read(&buffer, (0, 0), stage.size)?, values)?;
        }
        dxgi::present(chain)?;
        stage.pump()?;
    }
    values["present"] = dxgi::frame_times(start, FRAMES);
    Ok(())
}

/// An EGL display on a Direct3D 11 device the probe made.
struct Display {
    api: Win32AngleEglInterface,
    handle: isize,
    device: isize,
}

impl Display {
    fn new(stage: &Stage, device: &ID3D11Device) -> Result<Self> {
        let api = Win32AngleEglInterface::new().map_err(|error| Failure::new(error.to_string()))?;
        if !api.is_create_device_angle_available()
            || !api.egl().is_get_platform_display_ext_available()
        {
            return Err(Failure::unsupported(
                "EGL_ANGLE_device_creation / EGL_EXT_platform_device",
            ));
        }
        stage.step("eglCreateDeviceANGLE");
        let native =
            api.create_device_angle(EGL_D3D11_DEVICE_ANGLE, device.as_raw() as isize, None);
        if native == 0 {
            return Err(egl_failure(api.egl(), "eglCreateDeviceANGLE"));
        }
        let mut display = Self {
            api,
            handle: 0,
            device: native,
        };
        stage.step("eglGetPlatformDisplayEXT");
        display.handle =
            display
                .egl()
                .get_platform_display_ext(EGL_PLATFORM_DEVICE_EXT, native, None);
        if display.handle == 0 {
            return Err(egl_failure(display.egl(), "eglGetPlatformDisplayEXT"));
        }
        stage.step("eglInitialize");
        if !display.egl().initialize(display.handle, &mut 0, &mut 0) {
            return Err(egl_failure(display.egl(), "eglInitialize"));
        }
        Ok(display)
    }

    fn egl(&self) -> &EglInterface {
        self.api.egl()
    }

    fn entry(&self, name: &CStr) -> *const c_void {
        // SAFETY: a terminated name.
        unsafe { self.egl().get_proc_address(name.as_ptr()) }
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        if self.handle != 0 {
            self.egl().terminate(self.handle);
        }
        self.api.release_device_angle(self.device);
        let entry = self.entry(c"eglReleaseThread");
        if !entry.is_null() {
            // SAFETY: the signature of eglReleaseThread, which frees what EGL keeps for this thread.
            unsafe {
                std::mem::transmute::<*const c_void, unsafe extern "system" fn() -> u32>(entry)()
            };
        }
    }
}

fn egl_failure(egl: &EglInterface, call: &str) -> Failure {
    Failure {
        egl: Some(egl.get_error()),
        ..Failure::new(call)
    }
}

type GetString = unsafe extern "system" fn(u32) -> *const std::ffi::c_char;
type GetInteger = unsafe extern "system" fn(u32, *mut i32);
type GetError = unsafe extern "system" fn() -> u32;
type Finish = unsafe extern "system" fn();

/// The entry points of OpenGL ES the probe itself calls.
struct Gl {
    get_string: GetString,
    get_integer: GetInteger,
    get_error: GetError,
    finish: Finish,
}

/// A context of the newest version of OpenGL ES the device gives, 3 or 2.
struct Context<'a> {
    display: &'a Display,
    gl: Gl,
    config: isize,
    handle: isize,
}

impl<'a> Context<'a> {
    fn new(stage: &Stage, display: &'a Display, values: &mut Value) -> Result<Self> {
        let egl = display.egl();
        if !egl.bind_api(EGL_OPENGL_ES_API) {
            return Err(egl_failure(egl, "eglBindAPI"));
        }
        let mut last = Failure::unsupported("No EGL configuration");
        for (version, renderable) in [(3, EGL_OPENGL_ES3_BIT), (2, EGL_OPENGL_ES2_BIT)] {
            stage.step(&format!("eglCreateContext(OpenGL ES {version})"));
            match create_context(display, version, renderable) {
                Ok((config, handle)) => {
                    values["contexts"][format!("es{version}")] = json!({"status": "ok"});
                    values["context_es_major"] = json!(version);
                    let gl = Gl::load(display).inspect_err(|_| {
                        egl.destroy_context(display.handle, handle);
                    })?;
                    return Ok(Self {
                        display,
                        gl,
                        config,
                        handle,
                    });
                }
                Err(error) => {
                    values["contexts"][format!("es{version}")] = error.to_json();
                    last = error;
                }
            }
        }
        Err(last)
    }

    /// Needs a current surface for the strings, so it makes a small one of its own.
    fn describe(&self, values: &mut Value) {
        let egl = self.display.egl();
        let size = [EGL_WIDTH, 16, EGL_HEIGHT, 16, EGL_NONE];
        let surface = egl.create_pbuffer_surface(self.display.handle, self.config, Some(&size));
        if surface == 0 || !egl.make_current(self.display.handle, surface, surface, self.handle) {
            values["gl"] = egl_failure(egl, "eglCreatePbufferSurface / eglMakeCurrent").to_json();
        } else {
            let mut max_texture_size = 0;
            // SAFETY: the context is current and the place holds one integer.
            unsafe { (self.gl.get_integer)(GL_MAX_TEXTURE_SIZE, &mut max_texture_size) };
            values["gl"] = json!({
                "vendor": self.string(GL_VENDOR),
                "renderer": self.string(GL_RENDERER),
                "version": self.string(GL_VERSION),
                "shading_language_version": self.string(GL_SHADING_LANGUAGE_VERSION),
                "max_texture_size_px": max_texture_size,
            });
        }
        egl.make_current(self.display.handle, 0, 0, 0);
        if surface != 0 {
            egl.destroy_surface(self.display.handle, surface);
        }
    }

    fn string(&self, name: u32) -> Option<String> {
        // SAFETY: the context is current; the text is terminated and lives as long as the context.
        unsafe {
            let text = (self.gl.get_string)(name);
            (!text.is_null()).then(|| CStr::from_ptr(text).to_string_lossy().into_owned())
        }
    }

    fn check_gl(&self, call: &str) -> Result {
        // SAFETY: the context is current.
        match unsafe { (self.gl.get_error)() } {
            0 => Ok(()),
            code => Err(Failure::new(format!("{call}: glGetError 0x{code:04X}"))),
        }
    }

    fn finish(&self) -> Result {
        // SAFETY: the context is current.
        unsafe { (self.gl.finish)() };
        self.check_gl("glFinish")
    }
}

impl Drop for Context<'_> {
    fn drop(&mut self) {
        let egl = self.display.egl();
        egl.make_current(self.display.handle, 0, 0, 0);
        egl.destroy_context(self.display.handle, self.handle);
    }
}

fn create_context(display: &Display, version: i32, renderable: i32) -> Result<(isize, isize)> {
    let egl = display.egl();
    let wanted = [
        (EGL_SURFACE_TYPE, EGL_PBUFFER_BIT),
        (EGL_RENDERABLE_TYPE, renderable),
        (EGL_RED_SIZE, 8),
        (EGL_GREEN_SIZE, 8),
        (EGL_BLUE_SIZE, 8),
        (EGL_ALPHA_SIZE, 8),
    ];
    let attributes: Vec<i32> = wanted
        .iter()
        .flat_map(|&(name, value)| [name, value])
        .chain([EGL_NONE])
        .collect();
    let (mut configs, mut count) = ([0; 1], 0);
    if !egl.choose_configs(
        display.handle,
        &attributes,
        Some(&mut configs),
        1,
        &mut count,
    ) {
        return Err(egl_failure(egl, "eglChooseConfig"));
    }
    if count == 0 {
        return Err(Failure::unsupported(format!(
            "eglChooseConfig: no RGBA8 configuration for OpenGL ES {version}"
        )));
    }
    let context = egl.create_context(
        display.handle,
        configs[0],
        0,
        &[EGL_CONTEXT_MAJOR_VERSION, version, EGL_NONE],
    );
    if context == 0 {
        return Err(egl_failure(egl, "eglCreateContext"));
    }
    Ok((configs[0], context))
}

impl Gl {
    fn load(display: &Display) -> Result<Self> {
        let entry = |name: &CStr| {
            let address = display.entry(name);
            if address.is_null() {
                Err(Failure::unsupported(name.to_string_lossy()))
            } else {
                Ok(address)
            }
        };
        // SAFETY: the signatures of the named entry points.
        unsafe {
            Ok(Self {
                get_string: std::mem::transmute::<*const c_void, GetString>(entry(c"glGetString")?),
                get_integer: std::mem::transmute::<*const c_void, GetInteger>(entry(
                    c"glGetIntegerv",
                )?),
                get_error: std::mem::transmute::<*const c_void, GetError>(entry(c"glGetError")?),
                finish: std::mem::transmute::<*const c_void, Finish>(entry(c"glFinish")?),
            })
        }
    }
}

/// The back buffer of a chain as the current EGL surface.
struct Surface<'a> {
    display: &'a Display,
    handle: isize,
}

impl<'a> Surface<'a> {
    fn new(stage: &Stage, context: &Context<'a>, chain: &IDXGISwapChain1) -> Result<Self> {
        let (display, egl) = (context.display, context.display.egl());
        let buffer = dxgi::buffer::<ID3D11Texture2D>(chain, 0)?;
        let extensions = egl
            .query_string(display.handle, EGL_EXTENSIONS)
            .unwrap_or_default();
        let flexible = extensions.contains("EGL_ANGLE_flexible_surface_compatibility");
        let compatible = [
            EGL_FLEXIBLE_SURFACE_COMPATIBILITY_SUPPORTED_ANGLE,
            EGL_TRUE,
            EGL_NONE,
        ];
        stage.step("eglCreatePbufferFromClientBuffer(EGL_D3D_TEXTURE_ANGLE)");
        let handle = egl.create_pbuffer_from_client_buffer(
            display.handle,
            EGL_D3D_TEXTURE_ANGLE,
            buffer.as_raw() as isize,
            context.config,
            Some(if flexible {
                &compatible
            } else {
                &compatible[2..]
            }),
        );
        if handle == 0 {
            return Err(egl_failure(egl, "eglCreatePbufferFromClientBuffer"));
        }
        let surface = Self { display, handle };
        if egl.make_current(display.handle, handle, handle, context.handle) {
            Ok(surface)
        } else {
            Err(egl_failure(egl, "eglMakeCurrent"))
        }
    }
}

impl Drop for Surface<'_> {
    fn drop(&mut self) {
        self.display
            .egl()
            .make_current(self.display.handle, 0, 0, 0);
        self.display
            .egl()
            .destroy_surface(self.display.handle, self.handle);
    }
}
