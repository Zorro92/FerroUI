//! Direct3D 11: devices at one feature level, clears of a swap chain and readback.

use crate::com::{method, HResultContext, Present, Raw};
use crate::dxgi::{self, BGRA8};
use crate::pixels::{check_solid, Pixels, Rgba};
use crate::results::{check, nested, Result};
use crate::stage::{Stage, FRAMES};
use ferroui_microcom::{ComPtr, IUnknown, Interface};
use ferroui_win32::direct_x::*;
use serde_json::{json, Value};
use std::time::Instant;

/// The feature levels the probe asks for, each requested alone.
pub const LEVELS: [(&str, D3D_FEATURE_LEVEL); 5] = [
    ("11_1", D3D_FEATURE_LEVEL::D3D_FEATURE_LEVEL_11_1),
    ("11_0", D3D_FEATURE_LEVEL::D3D_FEATURE_LEVEL_11_0),
    ("10_1", D3D_FEATURE_LEVEL::D3D_FEATURE_LEVEL_10_1),
    ("10_0", D3D_FEATURE_LEVEL::D3D_FEATURE_LEVEL_10_0),
    ("9_3", D3D_FEATURE_LEVEL::D3D_FEATURE_LEVEL_9_3),
];

pub fn level(name: &str) -> D3D_FEATURE_LEVEL {
    let found = LEVELS.iter().find(|(level, _)| *level == name);
    found.expect("a feature level of the table").1
}

fn level_name(level: D3D_FEATURE_LEVEL) -> String {
    let found = LEVELS.iter().find(|(_, value)| value.0 == level.0);
    found.map_or_else(
        || format!("0x{:04X}", level.0),
        |(name, _)| (*name).to_owned(),
    )
}

pub struct Device {
    pub object: ComPtr<ID3D11Device>,
    pub adapter: ComPtr<IDXGIAdapter1>,
    pub level: D3D_FEATURE_LEVEL,
}

impl Device {
    /// A device of the graphics hardware that can share its textures with Direct2D.
    pub fn create(levels: &[D3D_FEATURE_LEVEL]) -> Result<Self> {
        const BGRA_SUPPORT: u32 = 0x20; // D3D11_CREATE_DEVICE_BGRA_SUPPORT
        const SDK_VERSION: u32 = 7; // D3D11_SDK_VERSION
        let hardware = D3D_DRIVER_TYPE::D3D_DRIVER_TYPE_HARDWARE;
        let (device, level) = DirectXUnmanagedMethods::d3d11_create_device(
            None,
            hardware,
            BGRA_SUPPORT,
            levels,
            SDK_VERSION,
        )
        .call("D3D11CreateDevice")?;
        let object = device.present("D3D11CreateDevice")?;
        let adapter = object
            .cast::<IDXGIDevice>()
            .call("IDXGIDevice")?
            .get_adapter()
            .call("IDXGIDevice::GetAdapter")?
            .present("IDXGIDevice::GetAdapter")?
            .cast()
            .call("IDXGIAdapter1")?;
        Ok(Self {
            object,
            adapter,
            level,
        })
    }

    pub fn describe(&self) -> Value {
        json!({"level": level_name(self.level), "adapter": nested(dxgi::describe(&self.adapter))})
    }

    pub fn factory(&self) -> Result<ComPtr<IDXGIFactory2>> {
        // SAFETY: a live adapter and a constant identifier.
        let raw = unsafe { self.adapter.get_parent(&IDXGIFactory2::IID) }
            .call("IDXGIAdapter::GetParent")?;
        // SAFETY: the call returned a counted reference to the interface asked for.
        unsafe { ComPtr::from_raw(raw.cast()) }.present("IDXGIAdapter::GetParent")
    }

    pub fn context(&self) -> Result<Context> {
        let mut raw = 0;
        // SAFETY: writes a counted reference to a pointer-sized place of this frame.
        unsafe { self.object.get_immediate_context(&mut raw) };
        // SAFETY: as above.
        unsafe { ComPtr::from_raw(raw as *mut IUnknown) }
            .present("GetImmediateContext")
            .map(Context)
    }

    pub fn target_view(&self, texture: &ID3D11Texture2D) -> Result<ComPtr<IUnknown>> {
        let call = "ID3D11Device::CreateRenderTargetView";
        self.object
            .create_render_target_view(texture.as_raw() as isize, 0)
            .call(call)?
            .present(call)
    }

    /// Copies an area of a BGRA texture that is the only mip level of its kind to the processor.
    pub fn read(
        &self,
        texture: &ID3D11Texture2D,
        (x, y): (u32, u32),
        size: (u32, u32),
    ) -> Result<Pixels> {
        let context = self.context()?;
        let staging = self.staging_texture(size)?;
        let area = Box11 {
            left: x,
            top: y,
            front: 0,
            right: x + size.0,
            bottom: y + size.1,
            back: 1,
        };
        let mut mapped = Mapped {
            data: std::ptr::null(),
            row_pitch: 0,
            depth_pitch: 0,
        };
        let this = context.0.as_raw().cast();
        // SAFETY: slots 46 (CopySubresourceRegion), 14 (Map) and 15 (Unmap) of
        // ID3D11DeviceContext. Both textures are of this device and have the same format, the area
        // is in the source, and the rows are read while the texture is mapped.
        unsafe {
            type Copy =
                unsafe extern "system" fn(Raw, Raw, u32, u32, u32, u32, Raw, u32, *const Box11);
            let (to, from) = (staging.as_raw().cast(), texture.as_raw().cast());
            method!(context.0, 46, Copy)(this, to, 0, 0, 0, 0, from, 0, &area);
            const READ: u32 = 1; // D3D11_MAP_READ
            type Map = unsafe extern "system" fn(Raw, Raw, u32, u32, u32, *mut Mapped) -> i32;
            let code = method!(context.0, 14, Map)(this, to, 0, READ, 0, &mut mapped);
            check("ID3D11DeviceContext::Map", code)?;
            let length = mapped.row_pitch as usize * (size.1 as usize - 1) + size.0 as usize * 4;
            let bytes = std::slice::from_raw_parts(mapped.data, length);
            let pixels = Pixels::from_rows(bytes, mapped.row_pitch as usize, size, true);
            method!(context.0, 15, unsafe extern "system" fn(Raw, Raw, u32))(this, to, 0);
            Ok(pixels)
        }
    }

    fn staging_texture(&self, (width, height): (u32, u32)) -> Result<ComPtr<ID3D11Texture2D>> {
        let mut desc = D3D11_TEXTURE2D_DESC {
            width,
            height,
            format: BGRA8,
            array_size: 1,
            mip_levels: 1,
            sample_desc: DXGI_SAMPLE_DESC {
                count: 1,
                quality: 0,
            },
            usage: D3D11_USAGE::D3D11_USAGE_STAGING,
            cpu_access_flags: 0x2_0000, // D3D11_CPU_ACCESS_READ
            ..Default::default()
        };
        // SAFETY: the description lives through the call, and there is no initial data.
        unsafe { self.object.create_texture2d(&mut desc, 0) }
            .call("ID3D11Device::CreateTexture2D")?
            .present("ID3D11Device::CreateTexture2D")
    }
}

/// D3D11_BOX.
#[repr(C)]
struct Box11 {
    left: u32,
    top: u32,
    front: u32,
    right: u32,
    bottom: u32,
    back: u32,
}

/// D3D11_MAPPED_SUBRESOURCE.
#[repr(C)]
struct Mapped {
    data: *const u8,
    row_pitch: u32,
    depth_pitch: u32,
}

/// The immediate context of a device.
pub struct Context(pub ComPtr<IUnknown>);

impl Context {
    pub fn clear(&self, view: &IUnknown, colour: Rgba) {
        // SAFETY: slot 50 of ID3D11DeviceContext (ClearRenderTargetView), a view of its device and
        // four components.
        unsafe {
            method!(
                self.0,
                50,
                unsafe extern "system" fn(Raw, Raw, *const [f32; 4])
            )(
                self.0.as_raw().cast(),
                view.as_raw().cast(),
                &components(colour),
            );
        }
    }

    /// Unbinds everything and submits the work, which lets the system destroy released chains.
    pub fn clear_state_and_flush(&self) {
        // SAFETY: slots 110 (ClearState) and 111 (Flush) of ID3D11DeviceContext.
        unsafe {
            method!(self.0, 110, unsafe extern "system" fn(Raw))(self.0.as_raw().cast());
            method!(self.0, 111, unsafe extern "system" fn(Raw))(self.0.as_raw().cast());
        }
    }
}

pub fn components(colour: Rgba) -> [f32; 4] {
    colour.map(|component| f32::from(component) / 255.0)
}

/// Whether one feature level gives a device, and what a 10.x device can compute.
pub fn check_level(name: &str, stage: &Stage, values: &mut Value) -> Result {
    stage.step("D3D11CreateDevice");
    let device = Device::create(&[level(name)])?;
    values["device"] = device.describe();
    if name.starts_with("10") {
        stage.step("ID3D11Device::CheckFeatureSupport");
        values["compute_shaders_4_x"] = nested(device.supports_compute_4_x().map(|yes| json!(yes)));
    }
    Ok(())
}

impl Device {
    /// D3D11_FEATURE_D3D10_X_HARDWARE_OPTIONS.
    fn supports_compute_4_x(&self) -> Result<bool> {
        let mut supported = 0i32;
        let feature = D3D11_FEATURE::D3D11_FEATURE_D3D10_X_HARDWARE_OPTIONS;
        // SAFETY: the structure of this feature is one BOOL.
        unsafe {
            self.object
                .check_feature_support(feature, (&raw mut supported).cast(), 4)
        }
        .call("CheckFeatureSupport(D3D10_X_HARDWARE_OPTIONS)")?;
        Ok(supported != 0)
    }
}

const COLOUR: Rgba = [30, 90, 200, 255];

/// Clears and presents a chain on the window.
pub fn present_to_window(stage: &Stage, values: &mut Value) -> Result {
    stage.step("D3D11CreateDevice");
    let device = Device::create(&LEVELS.map(|(_, level)| level))?;
    values["device"] = device.describe();
    let result = dxgi::window_chain(&*device.factory()?, &device.object, stage)
        .and_then(|chain| present_clears(stage, &device, &chain, COLOUR, values));
    device.context()?.clear_state_and_flush();
    result
}

/// Presents frames of one colour and reads a pixel of the last one back.
pub fn present_clears(
    stage: &Stage,
    device: &Device,
    chain: &IDXGISwapChain1,
    colour: Rgba,
    values: &mut Value,
) -> Result {
    let context = device.context()?;
    let buffer = dxgi::buffer::<ID3D11Texture2D>(chain, 0)?;
    let view = device.target_view(&buffer)?;
    stage.step("ID3D11DeviceContext::ClearRenderTargetView and IDXGISwapChain::Present");
    let start = Instant::now();
    for _ in 1..FRAMES {
        context.clear(&view, colour);
        dxgi::present(chain)?;
        stage.pump()?;
    }
    context.clear(&view, colour);
    stage.step("Readback of the back buffer");
    let pixel = device.read(&buffer, (stage.size.0 / 2, stage.size.1 / 2), (1, 1));
    dxgi::present(chain)?;
    values["present"] = dxgi::frame_times(start, FRAMES);
    check_solid(pixel?.at(0, 0), colour, values)
}

const _: () = assert!(size_of::<Box11>() == 24 && size_of::<Mapped>() == 16);
