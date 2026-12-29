//! Swap chains shown by the compositor of the current view instead of the window itself.

use crate::com::{create, entry_point, guid, HResultContext, Present, Raw};
use crate::interop::IClosable;
use crate::pixels::Rgba;
use crate::results::{Failure, Result};
use crate::stage::Stage;
use crate::{d3d11, d3d12, dxgi};
use ferroui_microcom::{ComPtr, Guid, IUnknown, Interface};
use ferroui_win32::direct_x::{IDXGIDevice, IDXGISwapChain1};
use ferroui_win32::win_rt::numerics::Vector2;
use ferroui_win32::win_rt::{
    CompositionStretch, HStringInterop, ICompositionBrush, ICompositionTarget, ICompositor,
    ICompositorInterop, ISpriteVisual, IVisual, WinRTColor,
};
use serde_json::{json, Value};

/// A compositor with one visual that fills the view. It leaves the view when it is dropped.
pub struct Scene {
    compositor: ComPtr<ICompositor>,
    target: ComPtr<ICompositionTarget>,
    sprite: ComPtr<ISpriteVisual>,
}

impl Scene {
    pub fn new(stage: &Stage) -> Result<Self> {
        stage.step("RoActivateInstance(Windows.UI.Composition.Compositor)");
        let compositor: ComPtr<ICompositor> = activate("Windows.UI.Composition.Compositor")?
            .cast()
            .call("ICompositor")?;
        stage.step("Compositor.CreateTargetForCurrentView");
        let call = "Compositor.CreateTargetForCurrentView";
        let raw = compositor.create_target_for_current_view().call(call)?;
        // SAFETY: the method returned a counted reference to a CompositionTarget.
        let target = unsafe { ComPtr::<IUnknown>::from_raw(raw.cast()) }.present(call)?;
        let target = target
            .cast::<ICompositionTarget>()
            .call("ICompositionTarget")?;
        let call = "Compositor.CreateSpriteVisual";
        let sprite = compositor
            .create_sprite_visual()
            .call(call)?
            .present(call)?;
        let visual = sprite.cast::<IVisual>().call("IVisual")?;
        let (x, y) = (stage.size.0 as f32, stage.size.1 as f32);
        visual.set_size(Vector2 { x, y }).call("Visual.Size")?;
        target
            .set_root(Some(&visual))
            .call("CompositionTarget.Root")?;
        Ok(Self {
            compositor,
            target,
            sprite,
        })
    }

    pub fn show_chain(&self, chain: &IUnknown) -> Result {
        let interop = self
            .compositor
            .cast::<ICompositorInterop>()
            .call("ICompositorInterop")?;
        let call = "ICompositorInterop::CreateCompositionSurfaceForSwapChain";
        let surface = interop
            .create_composition_surface_for_swap_chain(Some(chain))
            .call(call)?
            .present(call)?;
        let call = "Compositor.CreateSurfaceBrush";
        let brush = self
            .compositor
            .create_surface_brush_with_surface(Some(&surface))
            .call(call)?
            .present(call)?;
        brush
            .set_stretch(CompositionStretch::Fill)
            .call("CompositionSurfaceBrush.Stretch")?;
        self.set_brush(
            &*brush
                .cast::<ICompositionBrush>()
                .call("ICompositionBrush")?,
        )
    }

    pub fn show_colour(&self, [red, green, blue, alpha]: Rgba) -> Result {
        let mut colour = WinRTColor::from_argb(alpha, red, green, blue);
        let call = "Compositor.CreateColorBrush";
        // SAFETY: the colour lives through the call.
        let brush = unsafe { self.compositor.create_color_brush_with_color(&mut colour) }
            .call(call)?
            .present(call)?;
        self.set_brush(
            &*brush
                .cast::<ICompositionBrush>()
                .call("ICompositionBrush")?,
        )
    }

    fn set_brush(&self, brush: &ICompositionBrush) -> Result {
        self.sprite
            .set_set_brush(Some(brush))
            .call("SpriteVisual.Brush")
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        // The target first: the view has at most one at a time. Its root stays set, because the
        // dcomp.dll of an Xbox Series X reads through a null pointer when the root is cleared.
        for object in [
            self.target.cast::<IClosable>(),
            self.sprite.cast(),
            self.compositor.cast(),
        ] {
            let _ = object.and_then(|object| object.close());
        }
    }
}

/// Activates a runtime class on this thread, whose apartment the host has made.
fn activate(class: &str) -> Result<ComPtr<IUnknown>> {
    type Activate = unsafe extern "system" fn(isize, *mut Raw) -> i32;
    let name = HStringInterop::new(Some(class)).call("WindowsCreateString")?;
    // SAFETY: the signature of RoActivateInstance and a string that lives through the call.
    unsafe {
        let entry: Activate = entry_point("combase.dll", c"RoActivateInstance")?;
        create(&format!("RoActivateInstance({class})"), |out| {
            entry(name.handle(), out)
        })
    }
}

/// Presents a chain of a Direct3D 11 device through the compositor.
pub fn present_d3d11(stage: &Stage, values: &mut Value) -> Result {
    stage.step("D3D11CreateDevice");
    let device = d3d11::Device::create(&d3d11::LEVELS.map(|(_, level)| level))?;
    values["device"] = device.describe();
    let scene = Scene::new(stage)?;
    let chain = compositor_chain(stage, &*device.factory()?, &device.object)?;
    scene.show_chain(&chain)?;
    let result = d3d11::present_clears(stage, &device, &chain, [160, 60, 190, 255], values);
    drop((scene, chain));
    device.context()?.clear_state_and_flush();
    result
}

/// Presents a chain of a Direct3D 12 command queue through the compositor.
pub fn present_d3d12(stage: &Stage, values: &mut Value) -> Result {
    let (device, queue) = d3d12::device_and_queue(stage, values)?;
    let scene = Scene::new(stage)?;
    let chain = compositor_chain(stage, &*dxgi::factory()?, &queue)?;
    scene.show_chain(&chain)?;
    d3d12::present_clears(stage, &device, &queue, &chain, [60, 170, 190, 255], values)
}

fn compositor_chain(
    stage: &Stage,
    factory: &ferroui_win32::direct_x::IDXGIFactory2,
    device: &IUnknown,
) -> Result<ComPtr<IDXGISwapChain1>> {
    stage.step("IDXGIFactory2::CreateSwapChainForComposition");
    dxgi::composition_chain(factory, device, stage.size)
}

/// The entry points of DirectComposition and the device interface each is asked for.
const DIRECT_COMPOSITION: [(&str, &std::ffi::CStr, &str); 3] = [
    (
        "DCompositionCreateDevice(IDCompositionDevice)",
        c"DCompositionCreateDevice",
        "c37ea93a-e7aa-450d-b16f-9746cb0407f3",
    ),
    (
        "DCompositionCreateDevice2(IDCompositionDevice2)",
        c"DCompositionCreateDevice2",
        "75f6468d-1b8e-447c-9bc6-75fea80b5b25",
    ),
    (
        "DCompositionCreateDevice2(IDCompositionDesktopDevice)",
        c"DCompositionCreateDevice2",
        "5f4633fe-1e08-4cb8-8c75-ce24333f5602",
    ),
];

/// Whether the DirectComposition devices can be made. Passes when all of them can.
pub fn check_direct_composition(stage: &Stage, values: &mut Value) -> Result {
    type CreateDevice = unsafe extern "system" fn(Raw, *const Guid, *mut Raw) -> i32;
    let device = d3d11::Device::create(&d3d11::LEVELS.map(|(_, level)| level))?;
    let dxgi_device = device.object.cast::<IDXGIDevice>().call("IDXGIDevice")?;
    let mut first_failure = Ok(());
    for (name, entry, iid) in DIRECT_COMPOSITION {
        stage.step(name);
        // SAFETY: the signature both entry points have, and a live DXGI device.
        let result = unsafe {
            entry_point::<CreateDevice>("dcomp.dll", entry).and_then(|entry| {
                create::<IUnknown>(name, |out| {
                    entry(dxgi_device.as_raw().cast(), &guid(iid), out)
                })
            })
        };
        values[name] = match &result {
            Ok(_) => json!({"status": "ok"}),
            Err(error) => error.to_json(),
        };
        first_failure = first_failure.and(result.map(drop));
    }
    first_failure.map_err(|error| Failure {
        detail: format!("First failure: {}", error.detail),
        ..error
    })
}
