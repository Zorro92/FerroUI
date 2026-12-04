//! Measures CPU-to-texture transfer with a GL completion boundary per iteration.

use crate::angle::Graphics;
use crate::probe::checkpoint;
use crate::results::{stats, Failure, Result};
use ferroui_uwp::RawWindow;
use glow::{HasContext, PixelUnpackData};
use serde_json::Value;
use std::time::Instant;

pub const ITERATIONS: usize = 20;

pub struct Pixels {
    pub width: i32,
    pub height: i32,
    data: Vec<u8>,
}

impl Pixels {
    pub fn new(width: i32, height: i32) -> Result<Self> {
        let len = (width * height * 4) as usize;
        let mut data = Vec::new();
        data.try_reserve_exact(len)
            .map_err(|_| Failure::new("Cannot allocate upload pixels"))?;
        data.resize(len, 0x65);
        Ok(Self {
            width,
            height,
            data,
        })
    }
}

pub fn measure(
    gfx: &Graphics<'_>,
    window: &RawWindow,
    pixels: &Pixels,
    sub_image: bool,
    pbo: bool,
    values: &mut Value,
) -> Result {
    if pbo && gfx.es < 3 {
        return Err(Failure::unsupported(
            "Pixel unpack buffers need OpenGL ES 3",
        ));
    }
    gfx.current_base()?;
    let gl = &gfx.gl;
    // SAFETY: current GL context, tightly packed RGBA8 data, and sized unpack
    // storage when PBO is selected. Both objects are released before returning.
    unsafe {
        gl.active_texture(glow::TEXTURE0);
        let texture = gl.create_texture().map_err(Failure::new)?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        let mut buffer = None;
        let result = (|| {
            if pbo {
                buffer = Some(gl.create_buffer().map_err(Failure::new)?);
                gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, buffer);
                gl.buffer_data_u8_slice(glow::PIXEL_UNPACK_BUFFER, &pixels.data, glow::STREAM_DRAW);
            }
            let internal = if gfx.es >= 3 { glow::RGBA8 } else { glow::RGBA };
            let image = |data| {
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    internal as i32,
                    pixels.width,
                    pixels.height,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    data,
                );
            };
            let data = || {
                if pbo {
                    PixelUnpackData::BufferOffset(0)
                } else {
                    PixelUnpackData::Slice(Some(&pixels.data))
                }
            };
            image(data());
            gl.finish();
            gfx.gl_check("Allocate or warm up upload texture")?;
            let mut rates = Vec::with_capacity(ITERATIONS);
            let mut times = Vec::with_capacity(ITERATIONS);
            for _ in 0..ITERATIONS {
                checkpoint(window)?;
                let start = Instant::now();
                if sub_image {
                    gl.tex_sub_image_2d(
                        glow::TEXTURE_2D,
                        0,
                        0,
                        0,
                        pixels.width,
                        pixels.height,
                        glow::RGBA,
                        glow::UNSIGNED_BYTE,
                        data(),
                    );
                } else {
                    image(data());
                }
                gl.finish();
                let elapsed = start.elapsed().as_secs_f64().max(1e-9);
                gfx.gl_check("Texture upload")?;
                times.push(elapsed * 1000.0);
                rates.push(pixels.data.len() as f64 / (1e6 * elapsed));
            }
            values["throughput"] = stats(rates, "MB/s");
            values["elapsed"] = stats(times, "ms/upload");
            Ok(())
        })();
        if let Some(buffer) = buffer {
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
            gl.delete_buffer(buffer);
        }
        gl.delete_texture(texture);
        result
    }
}
