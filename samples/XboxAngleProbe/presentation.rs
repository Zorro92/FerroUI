//! Independently tests DXGI color-space negotiation, GPU readback and HDMI mode changes.

use crate::angle::{import_configs, Graphics};
use crate::d3d::{self, Device, BGRA8, RGB10, RGBA16F};
use crate::probe::{checkpoint, nested};
use crate::results::{Failure, Result};
use ferroui_microcom::Interface;
use ferroui_opengl::egl::egl_consts::EGL_D3D_TEXTURE_ANGLE;
use ferroui_uwp::{hdmi, log_info, RawWindow};
use ferroui_win32::direct_x::DXGI_FORMAT;
use glow::HasContext;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::thread;
use std::time::{Duration, Instant};

pub const FORMATS: [(&str, DXGI_FORMAT, i32); 3] = [
    ("B8G8R8A8_UNORM", BGRA8, 0),
    ("R10G10B10A2_UNORM", RGB10, 12),
    ("R16G16B16A16_FLOAT", RGBA16F, 1),
];

pub struct Hdmi {
    display: hdmi::Display,
    request: RefCell<Option<hdmi::HdrRequest>>,
    restoring: Cell<bool>,
}

impl Hdmi {
    pub fn new() -> Result<Self> {
        Ok(Self {
            display: hdmi::Display::current_view()
                .map_err(|error| d3d::hr("HdmiDisplayInformation.GetForCurrentView", error))?,
            request: RefCell::new(None),
            restoring: Cell::new(false),
        })
    }

    pub fn inspect(&self, values: &mut Value) -> Result<Option<hdmi::Mode>> {
        let info = |mode: &hdmi::Mode| {
            mode.info()
                .map_err(|error| d3d::hr("HdmiDisplayMode properties", error))
        };
        values["current"] = nested(
            self.display
                .current_mode()
                .map_err(|error| d3d::hr("GetCurrentDisplayMode", error))
                .and_then(|mode| info(&mode))
                .map(mode_json),
        );
        let modes = self
            .display
            .supported_modes()
            .map_err(|error| d3d::hr("GetSupportedDisplayModes", error))?;
        let mut hdr_modes = Vec::new();
        let mut chosen = None;
        for mode in modes {
            let mode_info = info(&mode)?;
            if mode_info.hdr10_supported {
                hdr_modes.push(mode_json(mode_info));
                if chosen.is_none() {
                    chosen = Some(mode);
                }
            }
        }
        values["hdr10_modes"] = json!(hdr_modes);
        values["display_hdr"] = json!(if chosen.is_some() {
            "supported"
        } else {
            "unsupported"
        });
        Ok(chosen)
    }

    pub fn request(&self, window: &RawWindow, mode: &hdmi::Mode) -> Result {
        let request = self
            .display
            .request_hdr10(mode)
            .map_err(|error| d3d::hr("RequestSetCurrentDisplayModeAsync(Eotf2084)", error))?;
        self.request.replace(Some(request));
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            checkpoint(window)?;
            let result = self
                .request
                .borrow()
                .as_ref()
                .ok_or_else(|| Failure::new("HDR mode request was interrupted"))?
                .poll();
            match result.map_err(|error| d3d::hr("HDR mode request GetResults", error))? {
                Some(accepted) => {
                    self.request.replace(None);
                    return if accepted {
                        Ok(())
                    } else {
                        Err(Failure::new("HDMI broker declined HDR10"))
                    };
                }
                None if Instant::now() >= deadline => {
                    return Err(Failure::new("HDR mode request timed out"))
                }
                None => thread::sleep(Duration::from_millis(10)),
            }
        }
    }

    /// May be called before any HDR request and repeatedly from lifecycle paths.
    pub fn restore(&self, timeout: Duration) -> Result {
        if self.restoring.replace(true) {
            return Err(Failure::new("Restore already in progress"));
        }
        let result = (|| {
            if let Some(request) = self.request.replace(None) {
                let _ = request.cancel();
            }
            let action = self
                .display
                .restore_default()
                .map_err(|error| d3d::hr("SetDefaultDisplayModeAsync", error))?;
            let deadline = Instant::now() + timeout;
            loop {
                if action
                    .poll()
                    .map_err(|error| d3d::hr("Restore GetResults", error))?
                {
                    return Ok(());
                }
                if Instant::now() >= deadline {
                    return Err(Failure::new("Default display restore timed out"));
                }
                thread::sleep(Duration::from_millis(10));
            }
        })();
        self.restoring.set(false);
        result
    }
}

fn mode_json(info: hdmi::ModeInfo) -> Value {
    json!({
        "width_px": info.width, "height_px": info.height, "refresh_hz": info.refresh_hz,
        "bits_per_pixel": info.bits_per_pixel, "color_space": info.color_space,
        "pixel_encoding": info.pixel_encoding, "sdr_supported": info.sdr_supported,
        "hdr10_supported": info.hdr10_supported, "metadata_2086_supported": info.metadata_2086_supported
    })
}

pub fn draw(
    gfx: &Graphics<'_>,
    device: &Device,
    window: &RawWindow,
    format: (&str, DXGI_FORMAT, i32),
    size: (u32, u32),
    hold: Duration,
    values: &mut Value,
) -> Result {
    let (name, format, color_space) = format;
    let hwnd = window
        .window()
        .map_err(|error| d3d::hr("CoreWindow", error))?;
    let chain = device.swap_chain(&hwnd, size.0, size.1, format)?;
    values["created"] = json!(true);
    values["color_spaces"] = nested(d3d::color_spaces(&chain, color_space));
    values["output"] = nested(d3d::output(&chain));
    let result = (|| {
        let back_buffer = d3d::back_buffer(&chain)?;

        let matches: Vec<_> = gfx
            .configs_for(format, false)
            .into_iter()
            .map(|config| config.id())
            .collect();
        values["matching_egl_configs"] = json!(matches);
        let mut attempt = Failure::unsupported("No usable EGL config");
        let mut attempts = Vec::new();
        let mut target = None;
        for config in import_configs(gfx, format, false) {
            let base_config = gfx.fallback_config().id();
            let mut context_config = base_config;
            let result = gfx
                .wrap(
                    config,
                    back_buffer.as_raw() as isize,
                    EGL_D3D_TEXTURE_ANGLE,
                    size,
                    false,
                )
                .and_then(|mut surface| {
                    match surface.make_current() {
                        // Retry the same surface. A different result identifies the
                        // original context/surface pairing as the compatibility issue.
                        Err(error) if error.egl == Some(0x3009) && config.id() != base_config => {
                            attempts.push(json!({
                                "id": config.id(), "context_config": base_config,
                                "detail": error.detail, "egl": error.egl,
                                "reason": "EGL_BAD_MATCH with the base context"
                            }));
                            context_config = config.id();
                            surface.make_current_matching(config)?;
                        }
                        result => result?,
                    }
                    Ok(surface)
                });
            match result {
                Ok(surface) => {
                    values["egl_config_used"] = json!(config.id());
                    values["egl_context_config_used"] = json!(context_config);
                    target = Some(surface);
                    break;
                }
                Err(error) => {
                    attempts.push(json!({"id": config.id(), "context_config": context_config, "detail": error.detail, "egl": error.egl}));
                    attempt = error;
                }
            }
        }
        values["wrap_attempts"] = json!(attempts);
        let target = target.ok_or(attempt)?;
        let gain = if format == RGBA16F { "2.5" } else { "0.9" };
        let program = gfx.program(&format!(
        "precision highp float; varying vec2 uv; void main() {{ gl_FragColor = vec4(uv.x * {gain}, uv.y * .75, .25, 1.); }}"
    ))?;
        gfx.draw(&program, (size.0 as i32, size.1 as i32))?;
        let readback = check_gradient(gfx, size, format, values);
        drop(program);
        gfx.finish_group();
        drop(target);
        gfx.current_base()?;

        log_info(&format!("SHOWING {name} {}x{}", size.0, size.1));
        let code = chain.present(1, 0);
        values["present_hresult"] = json!(format!("0x{:08X}", code as u32));
        if code >= 0 {
            hold_for(window, hold)?;
        }
        readback
    })();
    drop(chain);
    // DXGI can defer flip-chain destruction even after its COM references
    // fall out of scope. Flush on failures as well as successful presents.
    if let Ok(context) = d3d::Context::new(&device.object) {
        context.flush();
    }
    result
}

pub fn hold_for(window: &RawWindow, hold: Duration) -> Result {
    let deadline = Instant::now() + hold;
    while Instant::now() < deadline {
        checkpoint(window)?;
        thread::sleep(Duration::from_millis(12));
    }
    Ok(())
}

fn check_gradient(
    gfx: &Graphics<'_>,
    size: (u32, u32),
    format: DXGI_FORMAT,
    values: &mut Value,
) -> Result {
    // SAFETY: querying the implementation's default framebuffer read format on the current pbuffer.
    let (implementation_format, implementation_type) = unsafe {
        (
            gfx.gl
                .get_parameter_i32(glow::IMPLEMENTATION_COLOR_READ_FORMAT) as u32,
            gfx.gl
                .get_parameter_i32(glow::IMPLEMENTATION_COLOR_READ_TYPE) as u32,
        )
    };
    let gain = if format == RGBA16F { 2.5 } else { 0.9 };
    let kinds = match format {
        RGBA16F => vec![
            (glow::RGBA, glow::FLOAT),
            (implementation_format, implementation_type),
            (glow::RGBA, glow::HALF_FLOAT),
        ],
        RGB10 => vec![
            (glow::RGBA, glow::UNSIGNED_INT_2_10_10_10_REV),
            (implementation_format, implementation_type),
        ],
        _ => vec![(glow::RGBA, glow::UNSIGNED_BYTE)],
    };
    let mut samples = Vec::new();
    let mut pass = true;
    for offset in [1, 2, 3] {
        let x = (size.0 * offset / 4) as i32;
        let y = (size.1 / 2) as i32;
        let expected = [
            (x as f32 + 0.5) * gain / size.0 as f32,
            (y as f32 + 0.5) * 0.75 / size.1 as f32,
            0.25,
        ];
        let mut last = Failure::unsupported("No native-precision GL readback layout");
        let mut read = None;
        for (layout, kind) in kinds.iter().copied() {
            if (layout != glow::RGBA && layout != glow::BGRA)
                || (format == RGBA16F && !matches!(kind, glow::HALF_FLOAT | 0x8D61 | glow::FLOAT))
                || (format == RGB10 && kind != glow::UNSIGNED_INT_2_10_10_10_REV)
            {
                continue;
            }
            let mut bytes = [0; 16];
            match gfx.pixel(x, y, layout, kind, &mut bytes) {
                Ok(()) => {
                    let mut pixel = rgb(&bytes, kind);
                    if layout == glow::BGRA {
                        pixel.swap(0, 2);
                    }
                    read = Some((pixel, layout, kind));
                    break;
                }
                Err(error) => last = error,
            }
        }
        let (pixel, layout, kind) = read.ok_or(last)?;
        let tolerance = if format == RGB10 {
            2.0 / 1023.0
        } else {
            2.0 / 255.0
        };
        pass &= pixel
            .iter()
            .zip(expected)
            .all(|(actual, expected)| (actual - expected).abs() < tolerance);
        samples.push(json!({"x_px": x, "y_px": y, "expected_rgb": expected, "actual_rgb": pixel, "gl_format": layout, "gl_type": kind}));
    }
    values["readback"] = json!(samples);
    if pass {
        Ok(())
    } else {
        Err(Failure::new(
            "Gradient readback differs from native-precision expected values",
        ))
    }
}

fn rgb(bytes: &[u8; 16], kind: u32) -> [f32; 3] {
    let word = |i| u32::from_ne_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    match kind {
        glow::FLOAT => [0, 4, 8].map(|i| f32::from_bits(word(i))),
        glow::HALF_FLOAT | 0x8D61 => [0, 2, 4]
            .map(|i| half::f16::from_bits(u16::from_ne_bytes([bytes[i], bytes[i + 1]])).to_f32()),
        glow::UNSIGNED_INT_2_10_10_10_REV => {
            [0, 10, 20].map(|shift| ((word(0) >> shift) & 1023) as f32 / 1023.0)
        }
        _ => [0, 1, 2].map(|i| f32::from(bytes[i]) / 255.0),
    }
}

/// Presents the startup or summary pattern and keeps the chain live for
/// memory sampling or the final event loop.
pub fn pattern(
    gfx: &Graphics<'_>,
    device: &Device,
    window: &RawWindow,
    label: &str,
    values: &mut Value,
) -> Result<ferroui_microcom::ComPtr<ferroui_win32::direct_x::IDXGISwapChain1>> {
    let size = window.pixel_size();
    let hwnd = window
        .window()
        .map_err(|error| d3d::hr("CoreWindow", error))?;
    let dimensions = (size.0 as u32, size.1 as u32);
    let chain = device.swap_chain(&hwnd, dimensions.0, dimensions.1, BGRA8)?;
    let buffer = d3d::back_buffer(&chain)?;
    let target = gfx.wrap(
        gfx.fallback_config(),
        buffer.as_raw() as isize,
        EGL_D3D_TEXTURE_ANGLE,
        dimensions,
        false,
    )?;
    target.make_current()?;
    let program = gfx.program("precision mediump float; varying vec2 uv; void main() { gl_FragColor = mix(vec4(.03,.10,.16,1.), vec4(.08,.65,.57,1.), step(.49,uv.x) * step(.49,uv.y)); }")?;
    gfx.draw(&program, size)?;
    gfx.finish();
    drop(target);
    log_info(&format!("SHOWING {label}"));
    let code = chain.present(1, 0);
    values["present_hresult"] = json!(format!("0x{:08X}", code as u32));
    if code < 0 {
        return Err(d3d::hr(
            "Pattern Present",
            ferroui_microcom::HResult(code as u32),
        ));
    }
    Ok(chain)
}
