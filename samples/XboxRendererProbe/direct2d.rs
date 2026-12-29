//! Direct2D, DirectWrite and the Windows Imaging Component over a Direct3D 11 device.

use crate::com::{create, entry_point, guid, method, HResultContext, Raw};
use crate::d3d11::{self, components, Device};
use crate::dxgi;
use crate::pixels::{Picture, Rgba, TEXT, WHITE};
use crate::results::{check, Failure, Result};
use crate::stage::{Stage, FRAMES};
use ferroui_microcom::{ComPtr, Guid, IUnknown, Interface};
use ferroui_win32::direct_x::{ID3D11Texture2D, IDXGIDevice, IDXGISurface, IDXGISwapChain1};
use serde_json::{json, Value};
use std::time::Instant;

const FACTORY1: &str = "bb12d362-daee-4b9a-aa1d-14ba401cfa1f";
const WRITE_FACTORY: &str = "b859ee5a-d838-4b5b-a2e8-1adc7d93db48";
const IMAGING_FACTORY_CLASS: &str = "cacaf262-9370-4615-a13b-9f5539da4c0a";
const IMAGING_FACTORY: &str = "ec5ec8a9-c395-4314-9c77-54d7a935ff70";
const BACKGROUND: Rgba = [20, 70, 60, 255];

/// Draws with a Direct2D device on a Direct3D 11 device of one feature level.
pub fn run(level: &str, stage: &Stage, values: &mut Value) -> Result {
    stage.step("D3D11CreateDevice");
    let device = Device::create(&[d3d11::level(level)])?;
    values["device"] = device.describe();
    stage.step("CoCreateInstance(WICImagingFactory)");
    values["wic_factory"] = match imaging_factory() {
        Ok(_) => json!({"status": "ok"}),
        Err(error) => error.to_json(),
    };
    let wic = values["wic_factory"]["status"] == "ok";
    let result = draw_on_window(stage, &device, values);
    device.context()?.clear_state_and_flush();
    result?;
    if wic {
        Ok(())
    } else {
        Err(Failure::new(
            "CoCreateInstance(WICImagingFactory); Direct2D and DirectWrite drew",
        ))
    }
}

fn draw_on_window(stage: &Stage, device: &Device, values: &mut Value) -> Result {
    let context = DrawingContext::new(stage, device)?;
    stage.step("DWriteCreateFactory");
    let format = text_format(stage.size.1)?;
    let chain = dxgi::window_chain(&*device.factory()?, &device.object, stage)?;
    let picture = Picture {
        left: BACKGROUND,
        right: BACKGROUND,
        ..Picture::gradient(stage.size.0, stage.size.1, false)
    };
    context.set_target(&chain)?;
    stage.step("ID2D1DeviceContext::DrawText and EndDraw");
    let start = Instant::now();
    for frame in 1..=FRAMES {
        context.draw(&picture, &format)?;
        if frame == FRAMES {
            stage.step("Readback of the back buffer");
            let buffer = dxgi::buffer::<ID3D11Texture2D>(&chain, 0)?;
            picture.check(&device.read(&buffer, (0, 0), stage.size)?, values)?;
        }
        dxgi::present(&chain)?;
        stage.pump()?;
    }
    values["present"] = dxgi::frame_times(start, FRAMES);
    Ok(())
}

/// An ID2D1DeviceContext and its white brush.
struct DrawingContext {
    context: ComPtr<IUnknown>,
    brush: ComPtr<IUnknown>,
}

/// D2D1_BITMAP_PROPERTIES1.
#[repr(C)]
struct BitmapProperties {
    format: u32,
    alpha_mode: u32,
    dpi: [f32; 2],
    options: u32,
    colour_context: Raw,
}

const _: () = assert!(size_of::<BitmapProperties>() == 32);

impl DrawingContext {
    fn new(stage: &Stage, device: &Device) -> Result<Self> {
        type CreateFactory = unsafe extern "system" fn(u32, *const Guid, Raw, *mut Raw) -> i32;
        type CreateDevice = unsafe extern "system" fn(Raw, Raw, *mut Raw) -> i32;
        type CreateContext = unsafe extern "system" fn(Raw, u32, *mut Raw) -> i32;
        type CreateBrush = unsafe extern "system" fn(Raw, *const [f32; 4], Raw, *mut Raw) -> i32;
        let dxgi_device = device.object.cast::<IDXGIDevice>().call("IDXGIDevice")?;
        stage.step("D2D1CreateFactory");
        // SAFETY: the signature of D2D1CreateFactory; then slots 17 (CreateDevice) of
        // ID2D1Factory1, 4 (CreateDeviceContext) of ID2D1Device and 8 (CreateSolidColorBrush) of
        // ID2D1RenderTarget. A factory of type zero is used on one thread, which this is.
        unsafe {
            let entry: CreateFactory = entry_point("d2d1.dll", c"D2D1CreateFactory")?;
            let factory = create::<IUnknown>("D2D1CreateFactory", |out| {
                entry(0, &guid(FACTORY1), std::ptr::null_mut(), out)
            })?;
            stage.step("ID2D1Factory1::CreateDevice");
            let device = create::<IUnknown>("ID2D1Factory1::CreateDevice", |out| {
                method!(factory, 17, CreateDevice)(
                    factory.as_raw().cast(),
                    dxgi_device.as_raw().cast(),
                    out,
                )
            })?;
            stage.step("ID2D1Device::CreateDeviceContext");
            let context = create::<IUnknown>("ID2D1Device::CreateDeviceContext", |out| {
                method!(device, 4, CreateContext)(device.as_raw().cast(), 0, out)
            })?;
            let brush = create("ID2D1RenderTarget::CreateSolidColorBrush", |out| {
                let colour = components(WHITE);
                method!(context, 8, CreateBrush)(
                    context.as_raw().cast(),
                    &colour,
                    std::ptr::null_mut(),
                    out,
                )
            })?;
            Ok(Self { context, brush })
        }
    }

    /// Draws to the back buffer of `chain` from now on.
    fn set_target(&self, chain: &IDXGISwapChain1) -> Result {
        type CreateBitmap =
            unsafe extern "system" fn(Raw, Raw, *const BitmapProperties, *mut Raw) -> i32;
        let surface = dxgi::buffer::<IDXGISurface>(chain, 0)?;
        let properties = BitmapProperties {
            format: dxgi::BGRA8.0 as u32,
            alpha_mode: 3, // D2D1_ALPHA_MODE_IGNORE
            dpi: [96.0; 2],
            options: 3, // D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW
            colour_context: std::ptr::null_mut(),
        };
        let this = self.context.as_raw().cast();
        // SAFETY: slots 62 (CreateBitmapFromDxgiSurface) and 74 (SetTarget) of ID2D1DeviceContext.
        unsafe {
            let bitmap =
                create::<IUnknown>("ID2D1DeviceContext::CreateBitmapFromDxgiSurface", |out| {
                    method!(self.context, 62, CreateBitmap)(
                        this,
                        surface.as_raw().cast(),
                        &properties,
                        out,
                    )
                })?;
            method!(self.context, 74, unsafe extern "system" fn(Raw, Raw))(
                this,
                bitmap.as_raw().cast(),
            );
        }
        Ok(())
    }

    fn draw(&self, picture: &Picture, format: &ComPtr<IUnknown>) -> Result {
        type DrawText =
            unsafe extern "system" fn(Raw, *const u16, u32, Raw, *const [f32; 4], Raw, u32, u32);
        let this = self.context.as_raw().cast();
        let brush = self.brush.as_raw().cast();
        let [left, top, right, bottom] = picture.rectangle();
        let rounded = [left, top, right, bottom, picture.radius(), picture.radius()];
        let text: Vec<u16> = TEXT.encode_utf16().collect();
        // The box of the text starts at the top of its line, about one size above the baseline.
        let ((x, baseline), size) = (picture.text_origin(), picture.text_size());
        let area = [
            x,
            baseline - size * 1.08,
            picture.width as f32,
            baseline + size,
        ];
        // SAFETY: slots 48 (BeginDraw), 47 (Clear), 19 (FillRoundedRectangle), 27 (DrawText) and 49
        // (EndDraw) of ID2D1RenderTarget; the structures and the text live through each call.
        let code = unsafe {
            method!(self.context, 48, unsafe extern "system" fn(Raw))(this);
            let background = components(picture.left);
            method!(
                self.context,
                47,
                unsafe extern "system" fn(Raw, *const [f32; 4])
            )(this, &background);
            method!(
                self.context,
                19,
                unsafe extern "system" fn(Raw, *const [f32; 6], Raw)
            )(this, &rounded, brush);
            let (length, format) = (text.len() as u32, format.as_raw().cast());
            method!(self.context, 27, DrawText)(
                this,
                text.as_ptr(),
                length,
                format,
                &area,
                brush,
                0,
                0,
            );
            let end = method!(
                self.context,
                49,
                unsafe extern "system" fn(Raw, *mut u64, *mut u64) -> i32
            );
            end(this, std::ptr::null_mut(), std::ptr::null_mut())
        };
        check("ID2D1RenderTarget::EndDraw", code)
    }
}

impl Drop for DrawingContext {
    fn drop(&mut self) {
        // SAFETY: slot 74 of ID2D1DeviceContext (SetTarget): no target, which releases the buffer.
        unsafe {
            method!(self.context, 74, unsafe extern "system" fn(Raw, Raw))(
                self.context.as_raw().cast(),
                std::ptr::null_mut(),
            );
        }
    }
}

/// An IDWriteTextFormat of the system's font.
fn text_format(height: u32) -> Result<ComPtr<IUnknown>> {
    type CreateFactory = unsafe extern "system" fn(u32, *const Guid, *mut Raw) -> i32;
    type CreateFormat = unsafe extern "system" fn(
        Raw,
        *const u16,
        Raw,
        u32,
        u32,
        u32,
        f32,
        *const u16,
        *mut Raw,
    ) -> i32;
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (family, locale) = (wide("Segoe UI"), wide("en-us"));
    let size = Picture::gradient(height, height, false).text_size();
    // SAFETY: the signature of DWriteCreateFactory, with the shared factory; then slot 15 of
    // IDWriteFactory (CreateTextFormat) with terminated names and the normal weight, style and
    // stretch.
    unsafe {
        let entry: CreateFactory = entry_point("dwrite.dll", c"DWriteCreateFactory")?;
        let factory = create::<IUnknown>("DWriteCreateFactory", |out| {
            entry(0, &guid(WRITE_FACTORY), out)
        })?;
        create("IDWriteFactory::CreateTextFormat", |out| {
            let (this, system_fonts) = (factory.as_raw().cast(), std::ptr::null_mut());
            let create_format = method!(factory, 15, CreateFormat);
            create_format(
                this,
                family.as_ptr(),
                system_fonts,
                400,
                0,
                5,
                size,
                locale.as_ptr(),
                out,
            )
        })
    }
}

fn imaging_factory() -> Result<ComPtr<IUnknown>> {
    use windows_sys::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    let (class, iid) = (guid(IMAGING_FACTORY_CLASS), guid(IMAGING_FACTORY));
    // SAFETY: both types are the 16 bytes of a GUID, and the thread has an apartment.
    unsafe {
        create("CoCreateInstance(WICImagingFactory)", |out| {
            let (class, iid) = ((&raw const class).cast(), (&raw const iid).cast());
            CoCreateInstance(class, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, iid, out)
        })
    }
}
