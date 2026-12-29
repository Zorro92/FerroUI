//! Adapters and swap chains.

use crate::com::{HResultContext, Present, Raw};
use crate::results::{Failure, Result};
use crate::stage::{Stage, Window};
use ferroui_microcom::{ComPtr, IUnknown, Interface};
use ferroui_win32::direct_x::*;
use serde_json::{json, Value};

pub const BGRA8: DXGI_FORMAT = DXGI_FORMAT(87);
pub const BUFFERS: u32 = 2;
const DXGI_ERROR_NOT_FOUND: i32 = 0x887A_0002_u32 as i32;

pub fn factory() -> Result<ComPtr<IDXGIFactory2>> {
    DirectXUnmanagedMethods::create_dxgi_factory1()
        .call("CreateDXGIFactory1")?
        .present("CreateDXGIFactory1")?
        .cast()
        .call("IDXGIFactory2")
}

pub fn adapters() -> Result<Vec<ComPtr<IDXGIAdapter1>>> {
    let factory = factory()?;
    let mut adapters = Vec::new();
    loop {
        let mut raw: Raw = std::ptr::null_mut();
        // SAFETY: a live factory and the place of one pointer.
        let code = unsafe { factory.enum_adapters1(adapters.len() as u32, &mut raw) };
        if code == DXGI_ERROR_NOT_FOUND {
            return Ok(adapters);
        }
        if code < 0 {
            return Err(Failure::hresult("EnumAdapters1", code as u32));
        }
        // SAFETY: the call wrote a counted reference to an adapter.
        adapters.push(unsafe { ComPtr::from_raw(raw.cast()) }.present("EnumAdapters1")?);
    }
}

pub fn first_adapter() -> Result<ComPtr<IDXGIAdapter1>> {
    adapters()?
        .into_iter()
        .next()
        .ok_or_else(|| Failure::unsupported("EnumAdapters1 found no adapter"))
}

pub fn describe(adapter: &IDXGIAdapter1) -> Result<Value> {
    let desc = adapter.get_desc1().call("IDXGIAdapter1::GetDesc1")?;
    Ok(json!({
        "description": String::from_utf16_lossy(&desc.description).trim_end_matches('\0'),
        "vendor_id": format!("0x{:04X}", desc.vendor_id),
        "device_id": format!("0x{:04X}", desc.device_id),
        "software": desc.flags & 2 != 0, // DXGI_ADAPTER_FLAG_SOFTWARE
        "dedicated_video_bytes": desc.dedicated_video_memory,
        "shared_system_bytes": desc.shared_system_memory,
    }))
}

fn description((width, height): (u32, u32)) -> DXGI_SWAP_CHAIN_DESC1 {
    DXGI_SWAP_CHAIN_DESC1 {
        width,
        height,
        format: BGRA8,
        sample_desc: DXGI_SAMPLE_DESC {
            count: 1,
            quality: 0,
        },
        buffer_usage: 0x20, // DXGI_USAGE_RENDER_TARGET_OUTPUT
        buffer_count: BUFFERS,
        scaling: DXGI_SCALING::DXGI_SCALING_STRETCH,
        swap_effect: DXGI_SWAP_EFFECT::DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        alpha_mode: DXGI_ALPHA_MODE::DXGI_ALPHA_MODE_IGNORE,
        ..Default::default()
    }
}

/// A chain on the window. `device` is a Direct3D 11 device or a Direct3D 12 command queue.
pub fn window_chain(
    factory: &IDXGIFactory2,
    device: &IUnknown,
    stage: &Stage,
) -> Result<ComPtr<IDXGISwapChain1>> {
    let mut desc = description(stage.size);
    match &stage.window {
        Window::Core(window) => {
            let call = "IDXGIFactory2::CreateSwapChainForCoreWindow";
            stage.step(call);
            // SAFETY: the objects and the description live through the call.
            unsafe {
                factory.create_swap_chain_for_core_window(
                    Some(device),
                    Some(window),
                    &mut desc,
                    None,
                )
            }
            .call(call)?
            .present(call)
        }
        #[cfg(test)]
        Window::Handle(window) => {
            let call = "IDXGIFactory2::CreateSwapChainForHwnd";
            // SAFETY: as above, with a live window; a null description is a windowed chain.
            unsafe {
                factory.create_swap_chain_for_hwnd(
                    Some(device),
                    *window,
                    &mut desc,
                    std::ptr::null_mut(),
                    None,
                )
            }
            .call(call)?
            .present(call)
        }
    }
}

/// A chain for a visual of the compositor.
pub fn composition_chain(
    factory: &IDXGIFactory2,
    device: &IUnknown,
    size: (u32, u32),
) -> Result<ComPtr<IDXGISwapChain1>> {
    let call = "IDXGIFactory2::CreateSwapChainForComposition";
    // SAFETY: the objects and the description live through the call.
    unsafe { factory.create_swap_chain_for_composition(Some(device), &mut description(size), None) }
        .call(call)?
        .present(call)
}

pub fn buffer<T: Interface>(chain: &IDXGISwapChain1, index: u32) -> Result<ComPtr<T>> {
    let iid = T::IID;
    // SAFETY: a live chain and an identifier of this frame.
    let raw = unsafe { chain.get_buffer(index, &iid) }.call("IDXGISwapChain::GetBuffer")?;
    // SAFETY: the call returned a counted reference to the interface asked for.
    unsafe { ComPtr::from_raw(raw.cast()) }.present("IDXGISwapChain::GetBuffer")
}

/// Presents at the next vertical blank.
pub fn present(chain: &IDXGISwapChain1) -> Result {
    crate::results::check("IDXGISwapChain::Present", chain.present(1, 0))
}

/// The frames of a case and how long they took.
pub fn frame_times(start: std::time::Instant, frames: u32) -> Value {
    let elapsed = start.elapsed().as_secs_f64() * 1000.0;
    json!({"frames": frames, "elapsed_ms": elapsed, "per_frame_ms": elapsed / f64::from(frames.max(1))})
}
