//! Exercises shared and same-device decoder-style D3D11 resources through EGL.

use crate::angle::{import_configs, Graphics, Image, Program, Surface};
use crate::d3d::{self, Context, Device, Locked, SharedHandle, BGRA8, NV12, P010, RGB10, RGBA16F};
use crate::probe::{checkpoint, nested};
use crate::results::{record, stats, Failure, Result};
use crate::timer::Timer;
use ferroui_microcom::{ComPtr, IUnknown, Interface};
use ferroui_opengl::egl::egl_consts::{
    EGL_D3D_TEXTURE_2D_SHARE_HANDLE_ANGLE, EGL_D3D_TEXTURE_ANGLE,
};
use ferroui_uwp::RawWindow;
use ferroui_win32::direct_x::{
    ID3D11Texture2D, IDXGIKeyedMutex, D3D11_RESOURCE_MISC_FLAG as Misc, DXGI_FORMAT,
};
use glow::HasContext;
use serde_json::{json, Value};
use std::time::Instant;

pub const FRAMES: usize = 120;
pub const FORMATS: [(&str, DXGI_FORMAT); 5] = [
    ("BGRA8", BGRA8),
    ("RGBA16F", RGBA16F),
    ("R10G10B10A2", RGB10),
    ("NV12", NV12),
    ("P010", P010),
];
const DRAW_SIZE: (i32, i32) = (1920, 1080);

#[derive(Clone, Copy)]
pub enum Route {
    SamePbuffer,
    SameImage,
    DecoderImage,
    LegacyEgl,
    LegacyPbuffer,
    LegacyImage,
    NtPbuffer,
    NtImage,
}

impl Route {
    pub const ALL: [Self; 8] = [
        Self::SamePbuffer,
        Self::SameImage,
        Self::DecoderImage,
        Self::LegacyEgl,
        Self::LegacyPbuffer,
        Self::LegacyImage,
        Self::NtPbuffer,
        Self::NtImage,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::SamePbuffer => "same_device_pbuffer",
            Self::SameImage => "same_device_image",
            Self::DecoderImage => "decoder_device_image",
            Self::LegacyEgl => "legacy_egl_share_handle",
            Self::LegacyPbuffer => "legacy_open_pbuffer",
            Self::LegacyImage => "legacy_open_image",
            Self::NtPbuffer => "nt_open_pbuffer",
            Self::NtImage => "nt_open_image",
        }
    }

    fn same(self) -> bool {
        matches!(self, Self::SamePbuffer | Self::SameImage)
    }

    fn image(self) -> bool {
        matches!(
            self,
            Self::SameImage | Self::DecoderImage | Self::LegacyImage | Self::NtImage
        )
    }

    fn misc(self) -> Misc {
        match self {
            Self::LegacyEgl | Self::LegacyImage | Self::LegacyPbuffer => {
                Misc::D3D11_RESOURCE_MISC_SHARED
            }
            Self::NtImage | Self::NtPbuffer => {
                Misc::D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX
                    | Misc::D3D11_RESOURCE_MISC_SHARED_NTHANDLE
            }
            _ => Misc(0),
        }
    }
}

pub struct Case {
    pub format: DXGI_FORMAT,
    pub size: (u32, u32),
    pub route: Route,
}

pub fn measure(
    gfx: &Graphics<'_>,
    device: &Device,
    decoder: Option<&Device>,
    window: &RawWindow,
    case: Case,
    values: &mut Value,
) -> Result {
    gfx.current_base()?;
    let angle = gfx.display.device();
    let same_device = angle.as_ref().unwrap_or(&device.object);
    let producer = if case.route.same() {
        same_device
    } else {
        &decoder
            .ok_or_else(|| Failure::unsupported("Second D3D11 device unavailable"))?
            .object
    };
    let texture = d3d::texture(producer, case.size, case.format, case.route.misc())?;
    let nt = matches!(case.route, Route::NtPbuffer | Route::NtImage);
    let shared = if case.route.misc().0 != 0 {
        Some(d3d::share(&texture, nt)?)
    } else {
        None
    };
    values["consumer_device_source"] = json!(if angle.is_ok() {
        "EGL_EXT_device_query"
    } else {
        "device_supplied_to_EGL"
    });
    values["synchronization"] = json!(if nt {
        "keyed_mutex_0_to_1_to_0"
    } else {
        "D3D11_EVENT_and_Flush"
    });
    let import = |key| -> Result<(Imported<'_, '_>, Option<Locked>)> {
        let opened = match shared.as_ref() {
            Some(handle) if !matches!(case.route, Route::LegacyEgl) => {
                let angle = angle.as_ref().map_err(|error| Failure {
                    status: "unsupported",
                    detail: error.detail.clone(),
                    ..*error
                })?;
                Some(handle.open(angle)?)
            }
            _ => None,
        };
        let consumer = opened.as_ref().unwrap_or(&texture);
        let mutex = if nt { Some(get_mutex(consumer)?) } else { None };
        // Creating or binding an image can access the resource, so take ownership first.
        let lock = mutex
            .as_ref()
            .map(|mutex| Locked::acquire(mutex, key, 0))
            .transpose()?;
        let mut images = Vec::new();
        let mut pbuffer = None;
        let mut textures = Vec::new();
        let planes = if matches!(case.format, NV12 | P010) && case.route.image() {
            2
        } else {
            1
        };
        for plane in 0..planes {
            let gl_texture = Texture::new(&gfx.gl, plane)?;
            if case.route.image() {
                let image = gfx.image(consumer.as_raw() as isize, case.format, plane as i32)?;
                image.bind_texture()?;
                images.push(image);
            } else {
                let (kind, native) = match shared.as_ref() {
                    Some(SharedHandle::Legacy(handle))
                        if matches!(case.route, Route::LegacyEgl) =>
                    {
                        (EGL_D3D_TEXTURE_2D_SHARE_HANDLE_ANGLE, *handle)
                    }
                    _ => (EGL_D3D_TEXTURE_ANGLE, consumer.as_raw() as isize),
                };
                let mut last = Failure::unsupported("No texture-bindable EGL config");
                for config in import_configs(gfx, case.format, true) {
                    match gfx
                        .wrap(config, native, kind, case.size, true)
                        .and_then(|mut surface| {
                            surface.bind_texture()?;
                            Ok(surface)
                        }) {
                        Ok(surface) => {
                            pbuffer = Some(surface);
                            break;
                        }
                        Err(error) => last = error,
                    }
                }
                if pbuffer.is_none() {
                    if matches!(case.format, NV12 | P010) && last.egl == Some(0x300C) {
                        last.status = "unsupported";
                        last.detail = "pbuffer client buffers can't be planar YUV".into();
                    }
                    return Err(last);
                }
            }
            gl_texture.sampling();
            textures.push(gl_texture);
        }
        Ok((
            Imported {
                pbuffer,
                images,
                textures,
                _opened: opened,
            },
            lock,
        ))
    };

    // Probe import on the fresh resource before creating a query or writing a
    // frame. This tests API acceptance only. The timed passes verify pixels.
    let preflight = import(0);
    values["import"] = record(
        "import",
        json!({}),
        json!({}),
        preflight.as_ref().map(|_| ()).map_err(|error| Failure {
            detail: error.detail.clone(),
            ..*error
        }),
    );
    let (imported, lock) = preflight?;
    gfx.finish();
    drop(imported);
    if let Some(lock) = lock {
        lock.release()?;
    }

    let context = Context::new(producer)?;
    let writer_mutex = if nt { Some(get_mutex(&texture)?) } else { None };
    let event = if nt {
        None
    } else {
        Some(d3d::query(producer, 0)?)
    };
    let first = Frame::new(case.format, case.size, false)?;
    let second = Frame::new(case.format, case.size, true)?;
    let program = sampling_program(gfx, case.format)?;
    let timer = Timer::new(gfx, same_device);
    values["gpu_timer"] = json!(timer.backend());
    let source = Producer {
        context,
        texture: &texture,
        event,
        mutex: writer_mutex,
    };
    let seed = source.upload(&first);
    values["initial_write_sync"] = record(
        "initial_write_sync",
        json!({}),
        json!({}),
        seed.as_ref().map(|()| ()).map_err(|error| Failure {
            detail: error.detail.clone(),
            ..*error
        }),
    );
    seed?;

    let mut cpu_ms = Vec::with_capacity(FRAMES);
    let mut gpu_ms = Vec::with_capacity(FRAMES);
    let mut readback = Vec::new();
    let mut timer_failure = None;
    for frame in 0..FRAMES {
        checkpoint(window)?;
        // Keyed resources hand the same immutable frame back to the consumer for this pass.
        if nt && frame != 0 {
            source.publish()?;
        }
        let start = Instant::now();
        timer.start();
        let imported = import(1);
        let draw = match &imported {
            Ok((texture, _)) => texture.draw(gfx, &program),
            Err(_) => Ok(()),
        };
        // End the GPU query even if an import or sampling call failed.
        timer.stop();
        gfx.finish();
        let (imported, lock) = imported?;
        drop(imported);
        if let Some(lock) = lock {
            lock.release()?;
        }
        draw?;
        cpu_ms.push(start.elapsed().as_secs_f64() * 1000.0);
        match timer.elapsed_ms() {
            Ok(Some(ms)) => gpu_ms.push(ms),
            Ok(None) => {}
            Err(error) => timer_failure = Some(error),
        }
        if frame == 0 {
            let result = verify(gfx, &first, &mut readback);
            values["readback"] = json!(readback);
            result?;
        }
    }
    values["readback"] = json!(readback);
    values["import_draw_cpu"] = stats(cpu_ms, "ms/frame");
    values["import_draw_gpu"] = stats(gpu_ms, "ms/frame");
    if let Some(error) = timer_failure {
        values["gpu_timer_error"] = nested(Err(error));
    }

    // Re-import each producer update, because some ANGLE implementations copy
    // planar textures at import. Alternating patterns detects stale frames.
    let mut handoff = |write: &mut dyn FnMut(&Frame, usize) -> Result| -> Result<Value> {
        let mut times = Vec::with_capacity(FRAMES);
        for frame in 0..FRAMES {
            checkpoint(window)?;
            let index = (frame + 1) % 2;
            let pattern = [&first, &second][index];
            let start = Instant::now();
            write(pattern, index)?;
            let (imported, lock) = import(1)?;
            let draw = imported.draw(gfx, &program);
            gfx.finish();
            drop(imported);
            if let Some(lock) = lock {
                lock.release()?;
            }
            draw?;
            times.push(start.elapsed().as_secs_f64() * 1000.0);
            if frame < 2 {
                let result = verify(gfx, pattern, &mut readback);
                values["readback"] = json!(readback);
                result?;
            }
        }
        Ok(stats(times, "ms/frame"))
    };
    let cpu = handoff(&mut |frame, _| source.upload(frame));
    let gpu = (|| {
        // Prefill both sources outside the timed loop. The producer command stream
        // orders these uploads before CopyResource, including for keyed destinations.
        let make_source = |frame: &Frame| -> Result<ComPtr<ID3D11Texture2D>> {
            let texture = d3d::texture(producer, case.size, case.format, Misc(0))?;
            source.context.update(&texture, frame.pitch, &frame.bytes);
            Ok(texture)
        };
        let textures = [make_source(&first)?, make_source(&second)?];
        let ready = d3d::query(producer, 0)?;
        source.context.wait_for_write(&ready)?;
        handoff(&mut |_, index| source.copy(&textures[index]))
    })();
    for (metric, operation, result) in [
        ("write_sync_import_draw_cpu", "UpdateSubresource", &cpu),
        (
            "write_sync_import_draw_gpu_copy",
            "CopyResource from prefilled GPU texture",
            &gpu,
        ),
    ] {
        if let Ok(times) = result {
            values[metric] = times.clone();
        }
        values["producer_write_results"][metric] = record(
            metric,
            json!({"producer_write": operation}),
            json!({}),
            result.as_ref().map(|_| ()).map_err(|error| Failure {
                detail: error.detail.clone(),
                ..*error
            }),
        );
    }
    cpu.and(gpu).map(|_| ())
}

fn get_mutex(texture: &ComPtr<ID3D11Texture2D>) -> Result<ComPtr<IDXGIKeyedMutex>> {
    texture
        .cast()
        .map_err(|error| d3d::hr("IDXGIKeyedMutex", error))
}

struct Producer<'a> {
    context: Context,
    texture: &'a ID3D11Texture2D,
    event: Option<ComPtr<IUnknown>>,
    mutex: Option<ComPtr<IDXGIKeyedMutex>>,
}

impl Producer<'_> {
    fn upload(&self, frame: &Frame) -> Result {
        self.write(|| self.context.update(self.texture, frame.pitch, &frame.bytes))
    }

    fn copy(&self, source: &ID3D11Texture2D) -> Result {
        self.write(|| self.context.copy(self.texture, source))
    }

    fn write(&self, write: impl FnOnce()) -> Result {
        let lock = self
            .mutex
            .as_ref()
            .map(|mutex| Locked::acquire(mutex, 0, 1))
            .transpose()?;
        write();
        if let Some(event) = &self.event {
            self.context.wait_for_write(event)?;
        }
        if let Some(lock) = lock {
            self.context.flush();
            lock.release()?;
        }
        Ok(())
    }

    fn publish(&self) -> Result {
        if let Some(mutex) = &self.mutex {
            Locked::acquire(mutex, 0, 1)?.release()?;
        }
        Ok(())
    }
}

struct Imported<'g, 'd> {
    pbuffer: Option<Surface<'g, 'd>>,
    images: Vec<Image<'g, 'd>>,
    textures: Vec<Texture<'g>>,
    _opened: Option<ComPtr<ID3D11Texture2D>>,
}

impl Imported<'_, '_> {
    fn draw(&self, gfx: &Graphics<'_>, program: &Program<'_>) -> Result {
        for texture in &self.textures {
            texture.bind();
        }
        gfx.draw(program, DRAW_SIZE)
    }
}

impl Drop for Imported<'_, '_> {
    fn drop(&mut self) {
        // Binding to a pbuffer/image is released before deleting its GL texture name.
        self.pbuffer.take();
        self.images.clear();
    }
}

struct Texture<'a> {
    gl: &'a glow::Context,
    handle: glow::Texture,
    unit: u32,
}

impl<'a> Texture<'a> {
    fn new(gl: &'a glow::Context, unit: u32) -> Result<Self> {
        // SAFETY: a GLES context is current.
        let handle = unsafe { gl.create_texture() }.map_err(Failure::new)?;
        let texture = Self { gl, handle, unit };
        texture.bind();
        Ok(texture)
    }

    fn bind(&self) {
        // SAFETY: the bound name belongs to the current context.
        unsafe {
            self.gl.active_texture(glow::TEXTURE0 + self.unit);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.handle));
        }
    }

    fn sampling(&self) {
        // SAFETY: bound 2D texture on this unit in the current context.
        unsafe {
            for (property, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
                (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                self.gl
                    .tex_parameter_i32(glow::TEXTURE_2D, property, value as i32);
            }
        }
    }
}

impl Drop for Texture<'_> {
    fn drop(&mut self) {
        // SAFETY: this name belongs to the current context.
        unsafe { self.gl.delete_texture(self.handle) };
    }
}

fn sampling_program<'a>(gfx: &'a Graphics<'_>, format: DXGI_FORMAT) -> Result<Program<'a>> {
    let (r, gu, gv, b, neutral) = if format == P010 {
        (1.4746, 0.16455, 0.57135, 1.8814, 32768.0 / 65535.0)
    } else {
        (1.5748, 0.18732, 0.46812, 1.8556, 128.0 / 255.0)
    };
    let fragment = if matches!(format, NV12 | P010) {
        format!("precision highp float; varying vec2 uv; uniform sampler2D y_tex; uniform sampler2D uv_tex;
        void main() {{ float y = texture2D(y_tex,uv).r; vec2 c = texture2D(uv_tex,uv).rg - vec2({neutral:.9});
        gl_FragColor = vec4(y + {r}*c.y, y - {gu}*c.x - {gv}*c.y, y + {b}*c.x, 1.); }}")
    } else {
        "precision highp float; varying vec2 uv; uniform sampler2D y_tex; void main() { gl_FragColor = texture2D(y_tex, uv); }".to_owned()
    };
    let program = gfx.program(&fragment)?;
    // SAFETY: sampler locations belong to this linked program and the GL context is current.
    unsafe {
        gfx.gl.use_program(Some(program.1));
        for (name, unit) in [("y_tex", 0), ("uv_tex", 1)] {
            let location = gfx.gl.get_uniform_location(program.1, name);
            gfx.gl.uniform_1_i32(location.as_ref(), unit);
        }
    }
    Ok(program)
}

struct Frame {
    bytes: Vec<u8>,
    pitch: u32,
    expected: [[f32; 3]; 2],
}

impl Frame {
    fn new(format: DXGI_FORMAT, (width, height): (u32, u32), invert: bool) -> Result<Self> {
        let planar = matches!(format, NV12 | P010);
        let pixel_bytes = match format {
            RGBA16F => 8,
            NV12 => 1,
            P010 => 2,
            _ => 4,
        };
        let pitch = width * pixel_bytes;
        let rows = if planar { height + height / 2 } else { height };
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact((pitch * rows) as usize)
            .map_err(|_| Failure::new("Cannot allocate D3D frame data"))?;
        let expected = if planar {
            if invert {
                [[0.61, 0.68, 0.76], [0.28, 0.37, 0.43]]
            } else {
                [[0.18, 0.24, 0.31], [0.56, 0.65, 0.71]]
            }
        } else if invert {
            [[0.06, 0.63, 0.43], [0.75, 0.44, 0.22]]
        } else {
            [[0.17, 0.37, 0.81], [0.63, 0.23, 0.45]]
        };

        for row in 0..rows {
            for x in 0..width {
                let [r, g, b] = expected[usize::from(x >= width / 2)];
                match format {
                    NV12 | P010 => {
                        let (kr, kb) = if format == P010 {
                            (0.2627, 0.0593)
                        } else {
                            (0.2126, 0.0722)
                        };
                        let y = kr * r + (1.0 - kr - kb) * g + kb * b;
                        let chroma = if x % 2 == 0 {
                            (b - y) / (2.0 * (1.0 - kb))
                        } else {
                            (r - y) / (2.0 * (1.0 - kr))
                        };
                        if format == NV12 {
                            bytes.push(if row < height {
                                quantize(y, 255.0)
                            } else {
                                quantize(chroma + 128.0 / 255.0, 255.0)
                            } as u8);
                        } else {
                            let normalized = if row < height {
                                y
                            } else {
                                chroma + 512.0 / 1023.0
                            };
                            bytes.extend_from_slice(
                                &((quantize(normalized, 1023.0) as u16) << 6).to_le_bytes(),
                            );
                        }
                    }
                    RGBA16F => {
                        for channel in [r, g, b, 1.0] {
                            bytes.extend_from_slice(
                                &half::f16::from_f32(channel).to_bits().to_le_bytes(),
                            );
                        }
                    }
                    RGB10 => {
                        let packed = quantize(r, 1023.0)
                            | (quantize(g, 1023.0) << 10)
                            | (quantize(b, 1023.0) << 20)
                            | (3 << 30);
                        bytes.extend_from_slice(&packed.to_le_bytes());
                    }
                    _ => bytes.extend_from_slice(&[
                        quantize(b, 255.0) as u8,
                        quantize(g, 255.0) as u8,
                        quantize(r, 255.0) as u8,
                        255,
                    ]),
                }
            }
        }
        Ok(Self {
            bytes,
            pitch,
            expected,
        })
    }
}

fn quantize(value: f32, levels: f32) -> u32 {
    (value.clamp(0.0, 1.0) * levels).round() as u32
}

fn verify(gfx: &Graphics<'_>, frame: &Frame, samples: &mut Vec<Value>) -> Result {
    let mut pass = true;
    for (x, expected) in [DRAW_SIZE.0 / 4, 3 * DRAW_SIZE.0 / 4]
        .into_iter()
        .zip(frame.expected)
    {
        let mut rgba = [0; 4];
        gfx.pixel(
            x,
            DRAW_SIZE.1 / 2,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            &mut rgba,
        )?;
        let rgb = [rgba[0], rgba[1], rgba[2]].map(|value| f32::from(value) / 255.0);
        pass &= rgb
            .iter()
            .zip(expected)
            .all(|(actual, expected)| (actual - expected).abs() < 0.025);
        samples.push(json!({"x_px": x, "y_px": DRAW_SIZE.1 / 2, "expected_rgb": expected, "actual_rgb": rgb}));
    }
    if pass {
        Ok(())
    } else {
        Err(Failure::new(
            "Imported texture pixels differ from decoder pattern",
        ))
    }
}
