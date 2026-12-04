//! Owns one D3D11-backed EGL display, its context, and the probe's draw helpers.

use crate::d3d::{NV12, P010, RGB10, RGBA16F};
use crate::results::{Failure, Result};
use ferroui_microcom::{ComPtr, Interface};
use ferroui_opengl::egl::{egl_consts::*, EglInterface};
use ferroui_win32::direct_x::{ID3D11Device, DXGI_FORMAT};
use ferroui_win32::open_gl::angle::Win32AngleEglInterface;
use glow::HasContext;
use serde_json::{json, Value};
use std::ffi::{c_void, CStr};

const EGL_VERSION: i32 = 0x3054;
const EGL_CLIENT_APIS: i32 = 0x308D;
const EGL_CONFIG_ID: i32 = 0x3028;
const EGL_BIND_TO_TEXTURE_RGBA: i32 = 0x303A;
const EGL_COLOR_COMPONENT_TYPE_EXT: i32 = 0x3339;
const EGL_COLOR_COMPONENT_TYPE_FLOAT_EXT: i32 = 0x333B;
const EGL_D3D11_TEXTURE_ANGLE: i32 = 0x3484;
const EGL_D3D11_TEXTURE_PLANE_ANGLE: i32 = 0x3492;

pub struct Display {
    api: Win32AngleEglInterface,
    handle: isize,
    device: isize,
    client_extensions: String,
    extensions: String,
}

#[derive(Clone, Copy)]
pub struct Config {
    id: i32,
    handle: isize,
    rgba: [i32; 4],
    float: bool,
    bind_rgba: bool,
    surfaces: i32,
    renderable: i32,
    samples: i32,
}

impl Config {
    fn supports(&self, es: i32) -> bool {
        self.surfaces & EGL_PBUFFER_BIT != 0
            && self.samples == 0
            && self.renderable
                & if es == 3 {
                    EGL_OPENGL_ES3_BIT
                } else {
                    EGL_OPENGL_ES2_BIT
                }
                != 0
    }

    pub fn id(&self) -> i32 {
        self.id
    }
}

impl Display {
    pub fn new(device: &ID3D11Device) -> Result<Self> {
        let api = Win32AngleEglInterface::new().map_err(|error| Failure::new(error.to_string()))?;
        if !api.is_create_device_angle_available()
            || !api.egl().is_get_platform_display_ext_available()
        {
            return Err(Failure::unsupported(
                "EGL_ANGLE_device_creation / EGL_EXT_platform_device",
            ));
        }
        let client_extensions = api
            .egl()
            .query_string(0, EGL_EXTENSIONS)
            .unwrap_or_default();
        // SAFETY: the procedure name is a terminated C string.
        if unsafe {
            api.egl()
                .get_proc_address(c"eglReleaseDeviceANGLE".as_ptr())
        }
        .is_null()
        {
            return Err(Failure::unsupported("eglReleaseDeviceANGLE"));
        }
        let native =
            api.create_device_angle(EGL_D3D11_DEVICE_ANGLE, device.as_raw() as isize, None);
        if native == 0 {
            return Err(egl_failure(api.egl(), "eglCreateDeviceANGLE"));
        }
        let mut display = Self {
            api,
            handle: 0,
            device: native,
            client_extensions,
            extensions: String::new(),
        };
        display.handle =
            display
                .egl()
                .get_platform_display_ext(EGL_PLATFORM_DEVICE_EXT, native, None);
        if display.handle == 0 {
            return Err(display.failed("eglGetPlatformDisplayEXT"));
        }
        if !display.egl().initialize(display.handle, &mut 0, &mut 0) {
            return Err(display.failed("eglInitialize"));
        }
        display.extensions = display
            .egl()
            .query_string(display.handle, EGL_EXTENSIONS)
            .unwrap_or_default();
        Ok(display)
    }

    fn egl(&self) -> &EglInterface {
        self.api.egl()
    }

    pub fn failed(&self, what: &str) -> Failure {
        egl_failure(self.egl(), what)
    }

    pub fn supports(&self, name: &str) -> bool {
        self.extensions
            .split_ascii_whitespace()
            .any(|ext| ext == name)
    }

    pub fn proc(&self, name: &CStr) -> *const c_void {
        // SAFETY: name is a terminated EGL entry point name.
        unsafe { self.egl().get_proc_address(name.as_ptr()) }
    }

    pub fn device(&self) -> Result<ComPtr<ID3D11Device>> {
        let egl = self.egl();
        if !egl.is_query_display_attrib_ext_available()
            || !egl.is_query_device_attrib_ext_available()
        {
            return Err(Failure::unsupported("EGL_EXT_device_query"));
        }
        let mut device = 0;
        let mut d3d = 0;
        if !egl.query_display_attrib_ext(self.handle, EGL_DEVICE_EXT, &mut device) {
            return Err(self.failed("eglQueryDisplayAttribEXT(EGL_DEVICE_EXT)"));
        }
        if !egl.query_device_attrib_ext(device, EGL_D3D11_DEVICE_ANGLE, &mut d3d) {
            return Err(self.failed("eglQueryDeviceAttribEXT(EGL_D3D11_DEVICE_ANGLE)"));
        }
        // SAFETY: ANGLE returned a borrowed ID3D11Device for its initialized display.
        unsafe { ComPtr::from_raw_add_ref(d3d as *mut ID3D11Device) }
            .ok_or_else(|| Failure::new("EGL returned no D3D11 device"))
    }

    fn configs(&self, float: bool) -> Result<Vec<Config>> {
        let mut attrs = vec![
            EGL_SURFACE_TYPE,
            EGL_PBUFFER_BIT,
            EGL_RENDERABLE_TYPE,
            EGL_OPENGL_ES2_BIT,
        ];
        if float {
            attrs.extend([
                EGL_COLOR_COMPONENT_TYPE_EXT,
                EGL_COLOR_COMPONENT_TYPE_FLOAT_EXT,
            ]);
        }
        attrs.push(EGL_NONE);
        let mut count = 0;
        if !self
            .egl()
            .choose_configs(self.handle, &attrs, None, 0, &mut count)
        {
            return Err(self.failed("eglChooseConfig count"));
        }
        let mut configs = vec![0; count.max(0) as usize];
        if !self
            .egl()
            .choose_configs(self.handle, &attrs, Some(&mut configs), count, &mut count)
        {
            return Err(self.failed("eglChooseConfig"));
        }
        configs.truncate(count.max(0) as usize);
        Ok(configs
            .into_iter()
            .map(|handle| {
                let get = |attribute| {
                    let mut value = 0;
                    self.egl()
                        .get_config_attrib(self.handle, handle, attribute, &mut value);
                    value
                };
                Config {
                    handle,
                    id: get(EGL_CONFIG_ID),
                    rgba: [EGL_RED_SIZE, EGL_GREEN_SIZE, EGL_BLUE_SIZE, EGL_ALPHA_SIZE].map(get),
                    float: self.supports("EGL_EXT_pixel_format_float")
                        && get(EGL_COLOR_COMPONENT_TYPE_EXT) == EGL_COLOR_COMPONENT_TYPE_FLOAT_EXT,
                    bind_rgba: get(EGL_BIND_TO_TEXTURE_RGBA) == EGL_TRUE,
                    surfaces: get(EGL_SURFACE_TYPE),
                    renderable: get(EGL_RENDERABLE_TYPE),
                    samples: get(EGL_SAMPLES),
                }
            })
            .collect())
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        if self.handle != 0 {
            self.egl().terminate(self.handle);
        }
        // EGL_ANGLE_device_creation exports a matching release entry point.
        self.api.release_device_angle(self.device);
        let entry = self.proc(c"eglReleaseThread");
        if !entry.is_null() {
            // SAFETY: the named core EGL entry releases this thread's EGL state.
            unsafe {
                let release =
                    std::mem::transmute::<*const c_void, unsafe extern "system" fn() -> u32>(entry);
                release();
            }
        }
    }
}

fn egl_failure(egl: &EglInterface, what: &str) -> Failure {
    Failure {
        egl: Some(egl.get_error()),
        ..Failure::new(what)
    }
}

pub struct Graphics<'a> {
    pub display: &'a Display,
    pub gl: glow::Context,
    pub es: i32,
    configs: Vec<Config>,
    float_config_query: Value,
    base_config: Config,
    context: isize,
    base: isize,
}

impl<'a> Graphics<'a> {
    pub fn new(display: &'a Display) -> Result<Self> {
        let egl = display.egl();
        if !egl.bind_api(EGL_OPENGL_ES_API) {
            return Err(display.failed("eglBindAPI"));
        }
        let mut configs = display.configs(false)?;
        let float_config_query = if display.supports("EGL_EXT_pixel_format_float") {
            match display.configs(true) {
                Ok(float_configs) => {
                    let ids: Vec<_> = float_configs.iter().map(Config::id).collect();
                    for config in float_configs {
                        if !configs.iter().any(|existing| existing.id == config.id) {
                            configs.push(config);
                        }
                    }
                    json!({"status": "ok", "egl_config_ids": ids})
                }
                Err(error) => json!({"status": "failed", "detail": error.detail, "egl": error.egl}),
            }
        } else {
            json!({"status": "unsupported", "detail": "EGL_EXT_pixel_format_float absent"})
        };
        let mut last_error = Failure::unsupported("No RGBA8 EGL configuration for ES2 or ES3");
        for es in [3, 2] {
            for config in configs
                .iter()
                .filter(|c| c.supports(es) && c.rgba == [8, 8, 8, 8] && !c.float)
            {
                let context = egl.create_context(
                    display.handle,
                    config.handle,
                    0,
                    &[EGL_CONTEXT_MAJOR_VERSION, es, EGL_NONE],
                );
                if context == 0 {
                    last_error = display.failed("eglCreateContext");
                    continue;
                }
                let attrs = [EGL_WIDTH, 1920, EGL_HEIGHT, 1080, EGL_NONE];
                let base = egl.create_pbuffer_surface(display.handle, config.handle, Some(&attrs));
                if base == 0 || !egl.make_current(display.handle, base, base, context) {
                    last_error = display.failed("eglCreatePbufferSurface / eglMakeCurrent");
                    if base != 0 {
                        egl.destroy_surface(display.handle, base);
                    }
                    egl.destroy_context(display.handle, context);
                    continue;
                }
                // SAFETY: the EGL context is current and its loader returns the ABI
                // entry points for this GLES implementation.
                let gl =
                    unsafe { glow::Context::from_loader_function_cstr(|name| display.proc(name)) };
                return Ok(Self {
                    display,
                    gl,
                    es,
                    base_config: *config,
                    configs,
                    float_config_query,
                    context,
                    base,
                });
            }
        }
        Err(last_error)
    }

    pub fn capabilities(&self) -> Value {
        let d = self.display;
        let egl_string = |what| d.egl().query_string(d.handle, what);
        let mut extensions: Vec<_> = self.gl.supported_extensions().iter().collect();
        extensions.sort();
        // SAFETY: this probe has a current context on this thread.
        unsafe {
            json!({
                "egl_vendor": egl_string(EGL_VENDOR),
                "egl_version": egl_string(EGL_VERSION),
                "egl_client_apis": egl_string(EGL_CLIENT_APIS),
                "egl_extensions": d.extensions,
                "egl_client_extensions": d.client_extensions,
                "gl_vendor": self.gl.get_parameter_string(glow::VENDOR),
                "gl_renderer": self.gl.get_parameter_string(glow::RENDERER),
                "gl_version": self.gl.get_parameter_string(glow::VERSION),
                "gl_shading_language_version": self.gl.get_parameter_string(glow::SHADING_LANGUAGE_VERSION),
                "gl_extensions": extensions,
                "requested_es_major": self.es,
                "max_texture_size_px": self.gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE),
                "egl_float_config_query": self.float_config_query,
                "egl_configs": self.configs.iter().map(|c| json!({
                    "id": c.id, "rgba_bits": c.rgba, "float": c.float, "bind_rgba": c.bind_rgba,
                    "surface_flags": c.surfaces, "renderable_flags": c.renderable, "samples": c.samples
                })).collect::<Vec<_>>()
            })
        }
    }

    pub fn gl_check(&self, what: &str) -> Result {
        // SAFETY: context is current.
        let code = unsafe { self.gl.get_error() };
        if code == glow::NO_ERROR {
            Ok(())
        } else {
            Err(Failure {
                gl: Some(code),
                ..Failure::new(what)
            })
        }
    }

    pub fn finish(&self) {
        // SAFETY: context is current.
        unsafe { self.gl.finish() };
    }

    pub fn finish_group(&self) {
        // SAFETY: the base context is current. Unbind the last program so
        // a deleted program's executable can be freed before taking a sample.
        unsafe { self.gl.use_program(None) };
        self.finish();
    }

    pub fn current_base(&self) -> Result {
        self.make_current(self.base)
    }

    fn make_current(&self, surface: isize) -> Result {
        if self
            .display
            .egl()
            .make_current(self.display.handle, surface, surface, self.context)
        {
            Ok(())
        } else {
            Err(self.display.failed("eglMakeCurrent"))
        }
    }

    pub fn configs_for(&self, format: DXGI_FORMAT, bind: bool) -> Vec<Config> {
        let (bits, float) = match format {
            RGBA16F => ([16, 16, 16, 16], true),
            RGB10 => ([10, 10, 10, 2], false),
            _ => ([8, 8, 8, 8], false),
        };
        self.configs
            .iter()
            .filter(|config| {
                config.supports(self.es)
                    && config.rgba == bits
                    && config.float == float
                    && (!bind || config.bind_rgba)
            })
            .copied()
            .collect()
    }

    pub fn fallback_config(&self) -> Config {
        self.base_config
    }

    pub fn wrap(
        &self,
        config: Config,
        buffer: isize,
        kind: i32,
        size: (u32, u32),
        bind: bool,
    ) -> Result<Surface<'_, 'a>> {
        let required = if kind == EGL_D3D_TEXTURE_ANGLE {
            "EGL_ANGLE_d3d_texture_client_buffer"
        } else {
            "EGL_ANGLE_d3d_share_handle_client_buffer"
        };
        if !self.display.supports(required) {
            return Err(Failure::unsupported(required));
        }
        let mut attrs = Vec::new();
        if kind == EGL_D3D_TEXTURE_2D_SHARE_HANDLE_ANGLE {
            attrs.extend([EGL_WIDTH, size.0 as i32, EGL_HEIGHT, size.1 as i32]);
        }
        if bind {
            attrs.extend([
                EGL_TEXTURE_TARGET,
                EGL_TEXTURE_2D,
                EGL_TEXTURE_FORMAT,
                EGL_TEXTURE_RGBA,
            ]);
        }
        if self
            .display
            .supports("EGL_ANGLE_flexible_surface_compatibility")
        {
            attrs.extend([EGL_FLEXIBLE_SURFACE_COMPATIBILITY_SUPPORTED_ANGLE, EGL_TRUE]);
        }
        attrs.push(EGL_NONE);
        let d = self.display;
        let surface = d.egl().create_pbuffer_from_client_buffer(
            d.handle,
            kind,
            buffer,
            config.handle,
            Some(&attrs),
        );
        if surface == 0 {
            return Err(d.failed("eglCreatePbufferFromClientBuffer"));
        }
        Ok(Surface {
            graphics: self,
            surface,
            bound: false,
            context: 0,
        })
    }

    pub fn image(&self, native: isize, format: DXGI_FORMAT, plane: i32) -> Result<Image<'_, 'a>> {
        let d = self.display;
        if !d.supports("EGL_ANGLE_image_d3d11_texture")
            || !d.egl().is_create_image_khr_available()
            || !d.egl().is_destroy_image_khr_available()
            || !self.gl.supported_extensions().contains("GL_OES_EGL_image")
        {
            return Err(Failure::unsupported(
                "EGL_ANGLE_image_d3d11_texture / GL_OES_EGL_image",
            ));
        }
        let attrs = if format == NV12 || format == P010 {
            &[EGL_D3D11_TEXTURE_PLANE_ANGLE, plane, EGL_NONE][..]
        } else {
            &[EGL_NONE][..]
        };
        let image = d
            .egl()
            .create_image_khr(d.handle, 0, EGL_D3D11_TEXTURE_ANGLE, native, attrs);
        if image == 0 {
            return Err(d.failed("eglCreateImageKHR"));
        }
        Ok(Image {
            graphics: self,
            image,
        })
    }

    pub fn program(&self, fragment: &str) -> Result<Program<'_>> {
        const VERTEX: &str = "attribute vec2 p; varying vec2 uv; void main() { uv = p * 0.5 + 0.5; gl_Position = vec4(p, 0., 1.); }";
        let gl = &self.gl;
        // SAFETY: source strings and object names belong to the current context.
        unsafe {
            let program = Program(gl, gl.create_program().map_err(Failure::new)?);
            for (kind, source) in [
                (glow::VERTEX_SHADER, VERTEX),
                (glow::FRAGMENT_SHADER, fragment),
            ] {
                let shader = gl.create_shader(kind).map_err(Failure::new)?;
                gl.shader_source(shader, source);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    let log = gl.get_shader_info_log(shader);
                    gl.delete_shader(shader);
                    return Err(Failure::new(format!("Shader compile: {log}")));
                }
                gl.attach_shader(program.1, shader);
                gl.delete_shader(shader);
            }
            gl.bind_attrib_location(program.1, 0, "p");
            gl.link_program(program.1);
            if !gl.get_program_link_status(program.1) {
                return Err(Failure::new(format!(
                    "Program link: {}",
                    gl.get_program_info_log(program.1)
                )));
            }
            Ok(program)
        }
    }

    pub fn draw(&self, program: &Program<'_>, size: (i32, i32)) -> Result {
        let gl = &self.gl;
        // One oversized triangle covers the surface without a shared diagonal.
        let vertices: Vec<_> = [-1.0f32, -1.0, 3.0, -1.0, -1.0, 3.0]
            .into_iter()
            .flat_map(f32::to_ne_bytes)
            .collect();
        // SAFETY: current context, six f32 values, and three vec2 vertices.
        unsafe {
            let buffer = gl.create_buffer().map_err(Failure::new)?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &vertices, glow::STREAM_DRAW);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 0, 0);
            gl.enable_vertex_attrib_array(0);
            gl.viewport(0, 0, size.0, size.1);
            gl.use_program(Some(program.1));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.disable_vertex_attrib_array(0);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.delete_buffer(buffer);
        }
        self.gl_check("Draw")
    }

    pub fn pixel(&self, x: i32, y: i32, format: u32, kind: u32, data: &mut [u8]) -> Result {
        // SAFETY: each caller uses a buffer large enough for the requested pixel format.
        unsafe {
            self.gl.read_pixels(
                x,
                y,
                1,
                1,
                format,
                kind,
                glow::PixelPackData::Slice(Some(data)),
            )
        };
        self.gl_check("glReadPixels")
    }
}

impl Drop for Graphics<'_> {
    fn drop(&mut self) {
        let d = self.display;
        d.egl().make_current(d.handle, 0, 0, 0);
        d.egl().destroy_surface(d.handle, self.base);
        d.egl().destroy_context(d.handle, self.context);
    }
}

pub struct Surface<'g, 'd> {
    graphics: &'g Graphics<'d>,
    surface: isize,
    bound: bool,
    context: isize,
}

impl Surface<'_, '_> {
    pub fn make_current(&self) -> Result {
        self.graphics.make_current(self.surface)
    }

    /// Use a dedicated context when the surface has a different EGL config.
    pub fn make_current_matching(&mut self, config: Config) -> Result {
        let d = self.graphics.display;
        let context = d.egl().create_context(
            d.handle,
            config.handle,
            0,
            &[EGL_CONTEXT_MAJOR_VERSION, self.graphics.es, EGL_NONE],
        );
        if context == 0 {
            return Err(d.failed("eglCreateContext with surface config"));
        }
        self.context = context;
        if !d
            .egl()
            .make_current(d.handle, self.surface, self.surface, context)
        {
            return Err(d.failed("eglMakeCurrent with surface config"));
        }
        Ok(())
    }

    pub fn bind_texture(&mut self) -> Result {
        let d = self.graphics.display;
        if d.egl()
            .bind_tex_image(d.handle, self.surface, EGL_BACK_BUFFER)
            == 0
        {
            return Err(d.failed("eglBindTexImage"));
        }
        self.bound = true;
        Ok(())
    }
}

impl Drop for Surface<'_, '_> {
    fn drop(&mut self) {
        let d = self.graphics.display;
        if self.bound {
            let entry = d.proc(c"eglReleaseTexImage");
            if !entry.is_null() {
                // SAFETY: the name above resolved to this EGL entry point.
                let release = unsafe {
                    std::mem::transmute::<
                        *const c_void,
                        unsafe extern "system" fn(isize, isize, i32) -> u32,
                    >(entry)
                };
                // SAFETY: the bound pbuffer is still live.
                unsafe { release(d.handle, self.surface, EGL_BACK_BUFFER) };
            }
        }
        if d.egl().get_current_surface(EGL_DRAW) == self.surface {
            let _ = self.graphics.current_base();
        }
        d.egl().destroy_surface(d.handle, self.surface);
        if self.context != 0 {
            d.egl().destroy_context(d.handle, self.context);
        }
    }
}

pub struct Image<'g, 'd> {
    graphics: &'g Graphics<'d>,
    image: isize,
}

impl Image<'_, '_> {
    pub fn bind_texture(&self) -> Result {
        let entry = self.graphics.display.proc(c"glEGLImageTargetTexture2DOES");
        if entry.is_null() {
            return Err(Failure::unsupported("glEGLImageTargetTexture2DOES"));
        }
        // SAFETY: the entry point was resolved by name and the image is live.
        unsafe {
            let bind: unsafe extern "system" fn(u32, isize) = std::mem::transmute(entry);
            bind(glow::TEXTURE_2D, self.image);
        }
        self.graphics.gl_check("glEGLImageTargetTexture2DOES")
    }
}

impl Drop for Image<'_, '_> {
    fn drop(&mut self) {
        let d = self.graphics.display;
        d.egl().destroy_image_khr(d.handle, self.image);
    }
}

pub struct Program<'a>(pub &'a glow::Context, pub glow::Program);

impl Drop for Program<'_> {
    fn drop(&mut self) {
        // SAFETY: the probe GL context still owns this program.
        unsafe { self.0.delete_program(self.1) };
    }
}

/// The standard EGL config is the fallback for formats ANGLE can recognize
/// from the D3D texture even when it does not enumerate a matching EGL config.
pub fn import_configs(gfx: &Graphics<'_>, format: DXGI_FORMAT, bind: bool) -> Vec<Config> {
    let mut configs = gfx.configs_for(format, bind);
    let fallback = gfx.fallback_config();
    if configs.iter().all(|config| config.id != fallback.id) {
        configs.push(fallback);
    }
    configs
}
