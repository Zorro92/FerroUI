//! wgpu 31 on Direct3D 12: a compute shader, an offscreen triangle and a surface that goes to the
//! compositor through the interface of a XAML swap chain panel.

use crate::composition::Scene;
use crate::interop::{ISwapChainPanelNative, ISwapChainPanelNativeImpl};
use crate::pixels::{check_solid, Pixels, Rgba};
use crate::results::{Failure, Result};
use crate::stage::{Stage, FRAMES};
use ferroui_microcom::{make_com, HResult, IUnknown, Interface};
use serde_json::{json, Value};
use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};
use wgpu31 as wgpu;

/// The futures of wgpu for native backends are ready or become so within `poll`.
fn wait_for<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(output) = future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            return output;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

struct Gpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    errors: Arc<Mutex<Vec<String>>>,
}

impl Gpu {
    fn new(stage: &Stage, values: &mut Value) -> Result<Self> {
        stage.step("wgpu::Instance::enumerate_adapters(DX12)");
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            flags: wgpu::InstanceFlags::empty(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapters = wait_for(instance.enumerate_adapters(wgpu::Backends::DX12));
        values["adapters"] = adapters
            .iter()
            .map(|adapter| describe_adapter(&adapter.get_info()))
            .collect();
        let adapter = adapters
            .into_iter()
            .next()
            .ok_or_else(|| Failure::unsupported("wgpu found no DX12 adapter"))?;
        values["features"] = json!(format!("{:?}", adapter.features()));
        values["limits"] = json!(format!("{:?}", adapter.limits()));
        stage.step("wgpu::Adapter::request_device");
        let request = adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("renderer probe"),
            required_limits: adapter.limits(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        });
        let (device, queue) = wait_for(request)
            .map_err(|error| Failure::new(format!("wgpu::Adapter::request_device: {error}")))?;
        let errors = Arc::new(Mutex::new(Vec::new()));
        let uncaptured = errors.clone();
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            uncaptured
                .lock()
                .expect("the list of errors")
                .push(error.to_string());
        }));
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            errors,
        })
    }

    /// Fails with the errors wgpu reported since the last call.
    fn check(&self, call: &str) -> Result {
        let errors = std::mem::take(&mut *self.errors.lock().expect("the list of errors"));
        if errors.is_empty() {
            Ok(())
        } else {
            Err(Failure::new(format!("{call}: {}", errors.join("; "))))
        }
    }

    fn wait_until_idle(&self) -> Result {
        let wait = wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(Duration::from_secs(20)),
        };
        self.device
            .poll(wait)
            .map(drop)
            .map_err(|error| Failure::new(format!("wgpu::Device::poll: {error}")))
    }

    fn shader(&self, source: &str) -> wgpu::ShaderModule {
        self.device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
    }

    fn readback_buffer(&self, size: u64) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        })
    }

    fn read(&self, buffer: &wgpu::Buffer) -> Result<Vec<u8>> {
        let outcome = Arc::new(Mutex::new(None));
        let mapped = outcome.clone();
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            *mapped.lock().expect("the result of the mapping") = Some(result);
        });
        self.wait_until_idle()?;
        match outcome.lock().expect("the result of the mapping").take() {
            Some(Ok(())) => {}
            Some(Err(error)) => {
                return Err(Failure::new(format!("wgpu::Buffer::map_async: {error}")))
            }
            None => return Err(Failure::new("wgpu::Buffer::map_async did not complete")),
        }
        let view = buffer
            .get_mapped_range(..)
            .map_err(|error| Failure::new(format!("wgpu::Buffer::get_mapped_range: {error}")))?;
        Ok(view.to_vec())
    }
}

fn describe_adapter(info: &wgpu::AdapterInfo) -> Value {
    json!({
        "name": info.name,
        "vendor_id": format!("0x{:04X}", info.vendor),
        "device_id": format!("0x{:04X}", info.device),
        "device_type": format!("{:?}", info.device_type),
        "driver": info.driver,
        "driver_info": info.driver_info,
        "backend": info.backend.to_string(),
    })
}

/// Runs a compute shader and draws a triangle without a window.
pub fn run_offscreen(stage: &Stage, values: &mut Value) -> Result {
    let gpu = Gpu::new(stage, values)?;
    stage.step("wgpu compute shader");
    let start = Instant::now();
    let compute = run_compute(&gpu);
    values["compute"] = outcome(&compute, start);
    stage.step("wgpu render pass");
    let start = Instant::now();
    let render = draw_offscreen(&gpu, values);
    values["render"] = outcome(&render, start);
    compute.and(render)
}

fn outcome(result: &Result, start: Instant) -> Value {
    let mut value = match result {
        Ok(()) => json!({"status": "ok"}),
        Err(error) => error.to_json(),
    };
    value["elapsed_ms"] = json!(start.elapsed().as_secs_f64() * 1000.0);
    value
}

const COMPUTE: &str = "
@group(0) @binding(0) var<storage, read_write> values: array<u32>;
@compute @workgroup_size(16) fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    values[id.x] = id.x * id.x + 7u;
}";

fn run_compute(gpu: &Gpu) -> Result {
    const COUNT: u32 = 64;
    let size = u64::from(COUNT) * 4;
    let pipeline = gpu
        .device
        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &gpu.shader(COMPUTE),
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
    gpu.check("wgpu::Device::create_compute_pipeline")?;
    let storage = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: storage.as_entire_binding(),
        }],
    });
    let readback = gpu.readback_buffer(size);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.dispatch_workgroups(COUNT / 16, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&storage, 0, &readback, 0, size);
    gpu.queue.submit([encoder.finish()]);
    gpu.check("wgpu compute pass")?;
    let bytes = gpu.read(&readback)?;
    let values = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| u32::from_le_bytes(*word));
    if values.eq((0..COUNT).map(|i| i * i + 7)) {
        Ok(())
    } else {
        Err(Failure::new(
            "The compute shader wrote other values than expected",
        ))
    }
}

const TRIANGLE: &str = "
@vertex fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corners = array(vec2(0.0, 0.8), vec2(-0.8, -0.8), vec2(0.8, -0.8));
    return vec4(corners[index], 0.0, 1.0);
}
@fragment fn fragment() -> @location(0) vec4<f32> { return vec4(1.0, 0.6, 0.0, 1.0); }";
const TRIANGLE_COLOUR: Rgba = [255, 153, 0, 255];
const BACKGROUND: wgpu::Color = wgpu::Color {
    r: 0.0,
    g: 0.2,
    b: 0.4,
    a: 1.0,
};
const BACKGROUND_COLOUR: Rgba = [0, 51, 102, 255];

fn triangle_pipeline(gpu: &Gpu, format: wgpu::TextureFormat) -> Result<wgpu::RenderPipeline> {
    let module = gpu.shader(TRIANGLE);
    let pipeline = gpu
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
    gpu.check("wgpu::Device::create_render_pipeline")?;
    Ok(pipeline)
}

/// Draws the triangle to `texture` and copies the texture to `copy_to`, when there is one.
fn draw_triangle(
    gpu: &Gpu,
    pipeline: &wgpu::RenderPipeline,
    texture: &wgpu::Texture,
    copy_to: Option<(&wgpu::Buffer, u32)>,
) {
    let view = texture.create_view(&Default::default());
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(BACKGROUND),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.draw(0..3, 0..1);
    }
    if let Some((buffer, bytes_per_row)) = copy_to {
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(bytes_per_row),
            rows_per_image: None,
        };
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer, layout },
            texture.size(),
        );
    }
    gpu.queue.submit([encoder.finish()]);
}

fn draw_offscreen(gpu: &Gpu, values: &mut Value) -> Result {
    const SIZE: u32 = 256;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let pipeline = triangle_pipeline(gpu, format)?;
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let readback = gpu.readback_buffer(u64::from(SIZE * SIZE * 4));
    draw_triangle(gpu, &pipeline, &texture, Some((&readback, SIZE * 4)));
    gpu.check("wgpu render pass")?;
    let pixels = Pixels::from_rows(
        &gpu.read(&readback)?,
        SIZE as usize * 4,
        (SIZE, SIZE),
        false,
    );
    check_solid(pixels.at(3, 3), BACKGROUND_COLOUR, values)?;
    check_solid(pixels.at(SIZE / 2, SIZE / 2), TRIANGLE_COLOUR, values)
}

/// Stands in for a XAML panel: shows the chain wgpu makes in the scene of the compositor.
struct ScenePanel {
    scene: Rc<Scene>,
}

impl ISwapChainPanelNativeImpl for ScenePanel {
    fn set_swap_chain(&self, swap_chain: Option<&IUnknown>) -> std::result::Result<(), HResult> {
        let shown = match swap_chain {
            Some(chain) => self.scene.show_chain(chain),
            None => self.scene.show_colour([0, 0, 0, 255]),
        };
        shown.map_err(|error| HResult(error.hresult.unwrap_or(HResult::UNEXPECTED.0)))
    }
}

/// Presents frames on a surface wgpu makes for a swap chain panel.
pub fn present_to_window(stage: &Stage, values: &mut Value) -> Result {
    let gpu = Gpu::new(stage, values)?;
    let scene = Rc::new(Scene::new(stage)?);
    let panel = make_com::<ISwapChainPanelNative, _>(ScenePanel {
        scene: scene.clone(),
    });
    stage.step("wgpu::Instance::create_surface_unsafe(SwapChainPanel)");
    let target = wgpu::SurfaceTargetUnsafe::SwapChainPanel(panel.as_raw().cast());
    // SAFETY: a live object with ISwapChainPanelNative, the only interface wgpu calls, whose count
    // of references the surface raises.
    let surface = unsafe { gpu.instance.create_surface_unsafe(target) }
        .map_err(|error| Failure::new(format!("wgpu::Instance::create_surface_unsafe: {error}")))?;
    let capabilities = surface.get_capabilities(&gpu.adapter);
    values["surface_formats"] = json!(format!("{:?}", capabilities.formats));
    values["surface_present_modes"] = json!(format!("{:?}", capabilities.present_modes));
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let mut config = surface
        .get_default_config(&gpu.adapter, stage.size.0, stage.size.1)
        .ok_or_else(|| {
            Failure::new("wgpu::Surface::get_default_config: the adapter cannot present")
        })?;
    config.format = format;
    config.usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
    stage.step("wgpu::Surface::configure");
    surface.configure(&gpu.device, &config);
    gpu.check("wgpu::Surface::configure")?;
    let pipeline = triangle_pipeline(&gpu, format)?;
    present_frames(stage, &gpu, &surface, &pipeline, values)?;
    gpu.wait_until_idle()
}

fn present_frames(
    stage: &Stage,
    gpu: &Gpu,
    surface: &wgpu::Surface,
    pipeline: &wgpu::RenderPipeline,
    values: &mut Value,
) -> Result {
    let (width, height) = stage.size;
    let bytes_per_row = (width * 4).next_multiple_of(256);
    let readback = gpu.readback_buffer(u64::from(bytes_per_row) * u64::from(height));
    stage.step("wgpu::Surface::get_current_texture and wgpu::Queue::present");
    let start = Instant::now();
    for frame in 1..=FRAMES {
        let texture = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            other => {
                gpu.check("wgpu::Surface::get_current_texture")?;
                return Err(Failure::new(format!(
                    "wgpu::Surface::get_current_texture: {other:?}"
                )));
            }
        };
        let copy = (frame == FRAMES).then_some((&readback, bytes_per_row));
        draw_triangle(gpu, pipeline, &texture.texture, copy);
        gpu.queue.present(texture);
        gpu.check("wgpu::Queue::present")?;
        stage.pump()?;
    }
    values["present"] = crate::dxgi::frame_times(start, FRAMES);
    stage.step("Readback of the surface texture");
    let pixels = Pixels::from_rows(
        &gpu.read(&readback)?,
        bytes_per_row as usize,
        stage.size,
        true,
    );
    check_solid(pixels.at(width / 2, height / 2), TRIANGLE_COLOUR, values)
}
