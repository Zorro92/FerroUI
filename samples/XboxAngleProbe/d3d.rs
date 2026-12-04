//! D3D11 and DXGI operations outside the framework's public bindings.

use crate::results::{query_ready, Failure, Result};
use ferroui_microcom::{ComPtr, Guid, HResult, IUnknown, Interface};
use ferroui_win32::direct_x::*;
use serde_json::{json, Value};
use std::ffi::c_void;
use std::ptr::null;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};

type Raw = *mut c_void;

// Missing methods are called only on the interface named by their SDK vtable.
// Each call site supplies its slot and exact ABI signature.
macro_rules! method {
    ($object:expr, $slot:literal, $signature:ty) => {{
        let this: Raw = $object.as_raw().cast();
        let vtable = *this.cast::<*const *const c_void>();
        std::mem::transmute::<*const c_void, $signature>(*vtable.add($slot))
    }};
}

const ADAPTER3: &str = "645967a4-1392-4310-a798-8053ce3e93fd";
const OUTPUT6: &str = "068346e8-aaec-4b84-add7-137f513f77a1";
const SWAP_CHAIN3: &str = "94d99bdb-f1f8-4ab0-b236-7da0170edab1";
const RESOURCE1: &str = "30961379-4609-4a41-998e-54fe567ee0c1";

pub const BGRA8: DXGI_FORMAT = DXGI_FORMAT(87);
pub const RGB10: DXGI_FORMAT = DXGI_FORMAT(24);
pub const RGBA16F: DXGI_FORMAT = DXGI_FORMAT(10);
pub const NV12: DXGI_FORMAT = DXGI_FORMAT(103);
pub const P010: DXGI_FORMAT = DXGI_FORMAT(104);

pub fn hr(operation: &str, code: HResult) -> Failure {
    Failure {
        hresult: Some(code.0),
        ..Failure::new(operation)
    }
}

fn check(operation: &str, code: i32) -> Result {
    HResult::check(code as u32).map_err(|error| hr(operation, error))
}

fn qi(object: &IUnknown, name: &str, iid: &str) -> Result<ComPtr<IUnknown>> {
    let iid = Guid::parse(iid).ok_or_else(|| Failure::new("Invalid interface identifier"))?;
    let mut raw = std::ptr::null_mut();
    // SAFETY: live COM object, identifier and writable out parameter.
    check(name, unsafe {
        object.query_interface_raw(&iid, &mut raw) as i32
    })?;
    // SAFETY: QueryInterface returned a counted reference.
    unsafe { ComPtr::from_raw(raw.cast()) }.ok_or_else(|| Failure::new(name))
}

pub struct Device {
    pub object: ComPtr<ID3D11Device>,
    pub adapter: ComPtr<IDXGIAdapter1>,
    pub level: i32,
}

impl Device {
    pub fn create(adapter: Option<&IDXGIAdapter1>) -> Result<Self> {
        use D3D_FEATURE_LEVEL as Level;
        let driver = if adapter.is_some() {
            D3D_DRIVER_TYPE::D3D_DRIVER_TYPE_UNKNOWN
        } else {
            D3D_DRIVER_TYPE::D3D_DRIVER_TYPE_HARDWARE
        };
        let (device, level) = DirectXUnmanagedMethods::d3d11_create_device(
            adapter,
            driver,
            0x20, // D3D11_CREATE_DEVICE_BGRA_SUPPORT
            &[
                Level::D3D_FEATURE_LEVEL_12_1,
                Level::D3D_FEATURE_LEVEL_12_0,
                Level::D3D_FEATURE_LEVEL_11_1,
                Level::D3D_FEATURE_LEVEL_11_0,
                Level::D3D_FEATURE_LEVEL_10_1,
                Level::D3D_FEATURE_LEVEL_10_0,
            ],
            7, // D3D11_SDK_VERSION
        )
        .map_err(|error| hr("D3D11CreateDevice", error))?;
        let object = device.ok_or_else(|| Failure::new("D3D11CreateDevice returned no device"))?;
        let dxgi = object
            .cast::<IDXGIDevice>()
            .map_err(|error| hr("IDXGIDevice", error))?;
        let adapter = dxgi
            .get_adapter()
            .map_err(|error| hr("GetAdapter", error))?
            .ok_or_else(|| Failure::new("GetAdapter returned no adapter"))?
            .cast()
            .map_err(|error| hr("IDXGIAdapter1", error))?;
        Ok(Self {
            object,
            adapter,
            level: level.0,
        })
    }

    pub fn description(&self) -> Result<Value> {
        let desc = self
            .adapter
            .get_desc1()
            .map_err(|error| hr("GetDesc1", error))?;
        Ok(json!({
            "description": String::from_utf16_lossy(&desc.description).trim_end_matches('\0'),
            "vendor_id": desc.vendor_id, "device_id": desc.device_id,
            "feature_level": format!("0x{:04X}", self.level),
            "dedicated_video_bytes": desc.dedicated_video_memory
        }))
    }

    pub fn swap_chain(
        &self,
        window: &IUnknown,
        width: u32,
        height: u32,
        format: DXGI_FORMAT,
    ) -> Result<ComPtr<IDXGISwapChain1>> {
        // SAFETY: the provided GUID requests IDXGIFactory2 from the adapter.
        let raw = unsafe { self.adapter.get_parent(&IDXGIFactory2::IID) }
            .map_err(|error| hr("IDXGIAdapter::GetParent", error))?;
        // SAFETY: GetParent supplies a counted reference of the requested interface.
        let factory = unsafe { ComPtr::<IDXGIFactory2>::from_raw(raw.cast()) }
            .ok_or_else(|| Failure::new("No DXGI factory"))?;
        let mut desc = DXGI_SWAP_CHAIN_DESC1 {
            width,
            height,
            format,
            sample_desc: DXGI_SAMPLE_DESC {
                count: 1,
                quality: 0,
            },
            buffer_usage: 0x20, // DXGI_USAGE_RENDER_TARGET_OUTPUT
            buffer_count: 2,
            scaling: DXGI_SCALING::DXGI_SCALING_STRETCH,
            swap_effect: DXGI_SWAP_EFFECT::DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            alpha_mode: DXGI_ALPHA_MODE::DXGI_ALPHA_MODE_IGNORE,
            ..Default::default()
        };
        // SAFETY: window, device and description live through the call.
        unsafe {
            factory.create_swap_chain_for_core_window(
                Some(&self.object),
                Some(window),
                &mut desc,
                None,
            )
        }
        .map_err(|error| hr("CreateSwapChainForCoreWindow", error))?
        .ok_or_else(|| Failure::new("No swap chain returned"))
    }
}

#[repr(C)]
#[derive(Default)]
struct MemoryInfo {
    budget: u64,
    usage: u64,
    available_for_reservation: u64,
    reservation: u64,
}

pub fn video_memory(adapter: Option<&IDXGIAdapter1>) -> Result<Value> {
    let adapter = qi(
        adapter.ok_or_else(|| Failure::unsupported("DXGI adapter unavailable"))?,
        "IDXGIAdapter3",
        ADAPTER3,
    )?;
    let query = |group| {
        let mut info = MemoryInfo::default();
        // SAFETY: queried IDXGIAdapter3 and supplied DXGI_QUERY_VIDEO_MEMORY_INFO.
        let code = unsafe {
            method!(
                adapter,
                14,
                unsafe extern "system" fn(Raw, u32, i32, *mut MemoryInfo) -> i32
            )(adapter.as_raw().cast(), 0, group, &mut info)
        };
        if code < 0 {
            return json!({"hresult": format!("0x{:08X}", code as u32)});
        }
        json!({"budget_bytes": info.budget, "usage_bytes": info.usage,
            "available_for_reservation_bytes": info.available_for_reservation,
            "reservation_bytes": info.reservation})
    };
    Ok(json!({"local": query(0), "non_local": query(1)}))
}

pub fn color_spaces(chain: &IDXGISwapChain1, desired: i32) -> Result<Value> {
    let chain = qi(chain, "IDXGISwapChain3", SWAP_CHAIN3)?;
    let mut values = serde_json::Map::new();
    for (name, space) in [
        ("G22_NONE_P709", 0),
        ("G2084_NONE_P2020", 12),
        ("G10_NONE_P709", 1),
    ] {
        let mut support = 0u32;
        // SAFETY: the pointer is IDXGISwapChain3 and support is writable.
        let (check_code, set_code) = unsafe {
            let query = method!(
                chain,
                37,
                unsafe extern "system" fn(Raw, i32, *mut u32) -> i32
            );
            let set = method!(chain, 38, unsafe extern "system" fn(Raw, i32) -> i32);
            (
                query(chain.as_raw().cast(), space, &mut support),
                set(chain.as_raw().cast(), space),
            )
        };
        values.insert(
            name.into(),
            json!({
                "check_hresult": format!("0x{:08X}", check_code as u32),
                "support_flags": support,
                "set_hresult": format!("0x{:08X}", set_code as u32)
            }),
        );
    }
    // SAFETY: IDXGISwapChain3::SetColorSpace1. Leave this case's color space selected.
    let code = unsafe {
        method!(chain, 38, unsafe extern "system" fn(Raw, i32) -> i32)(
            chain.as_raw().cast(),
            desired,
        )
    };
    values.insert("selected_color_space".into(), json!(desired));
    values.insert(
        "selected_hresult".into(),
        json!(format!("0x{:08X}", code as u32)),
    );
    Ok(Value::Object(values))
}

#[repr(C)]
struct OutputDesc {
    device_name: [u16; 32],
    desktop_coordinates: [i32; 4],
    attached_to_desktop: i32,
    rotation: i32,
    monitor: isize,
    bits_per_color: u32,
    color_space: i32,
    primaries_and_white_point: [f32; 8],
    min_luminance: f32,
    max_luminance: f32,
    max_full_frame_luminance: f32,
}

pub fn output(chain: &IDXGISwapChain1) -> Result<Value> {
    let output = chain
        .get_containing_output()
        .map_err(|error| hr("GetContainingOutput", error))?
        .ok_or_else(|| Failure::unsupported("No containing output"))?;
    let output = qi(&output, "IDXGIOutput6", OUTPUT6)?;
    // SAFETY: DXGI_OUTPUT_DESC1 contains only primitive fields, and zero is valid for them.
    let mut desc: OutputDesc = unsafe { std::mem::zeroed() };
    // SAFETY: queried IDXGIOutput6, and desc is a writable DXGI_OUTPUT_DESC1.
    let code = unsafe {
        method!(
            output,
            27,
            unsafe extern "system" fn(Raw, *mut OutputDesc) -> i32
        )(output.as_raw().cast(), &mut desc)
    };
    check("IDXGIOutput6::GetDesc1", code)?;
    Ok(
        json!({"bits_per_color": desc.bits_per_color, "color_space": desc.color_space,
        "min_luminance_cd_m2": desc.min_luminance, "max_luminance_cd_m2": desc.max_luminance,
        "max_full_frame_luminance_cd_m2": desc.max_full_frame_luminance}),
    )
}

pub fn back_buffer(chain: &IDXGISwapChain1) -> Result<ComPtr<ID3D11Texture2D>> {
    // SAFETY: requests the zero-indexed DXGI back buffer as ID3D11Texture2D.
    let raw = unsafe { chain.get_buffer(0, &ID3D11Texture2D::IID) }
        .map_err(|error| hr("GetBuffer", error))?;
    // SAFETY: GetBuffer transferred a counted reference.
    unsafe { ComPtr::from_raw(raw.cast()) }.ok_or_else(|| Failure::new("No back buffer"))
}

pub fn texture(
    device: &ID3D11Device,
    size: (u32, u32),
    format: DXGI_FORMAT,
    misc: D3D11_RESOURCE_MISC_FLAG,
) -> Result<ComPtr<ID3D11Texture2D>> {
    let mut desc = D3D11_TEXTURE2D_DESC {
        width: size.0,
        height: size.1,
        format,
        array_size: 1,
        mip_levels: 1,
        sample_desc: DXGI_SAMPLE_DESC {
            count: 1,
            quality: 0,
        },
        bind_flags: D3D11_BIND_FLAG::D3D11_BIND_SHADER_RESOURCE
            | D3D11_BIND_FLAG::D3D11_BIND_RENDER_TARGET,
        misc_flags: misc,
        ..Default::default()
    };
    // SAFETY: the descriptor lives through the call. No initial data.
    unsafe { device.create_texture2d(&mut desc, 0) }
        .map_err(|error| hr("CreateTexture2D", error))?
        .ok_or_else(|| Failure::new("No texture returned"))
}

pub enum SharedHandle {
    Legacy(isize),
    Nt(HANDLE),
}

impl SharedHandle {
    pub fn open(&self, device: &ComPtr<ID3D11Device>) -> Result<ComPtr<ID3D11Texture2D>> {
        let mut iid = ID3D11Texture2D::IID;
        // SAFETY: handles originate from the corresponding DXGI sharing API.
        let opened = match *self {
            Self::Legacy(handle) => unsafe { device.open_shared_resource(handle, &mut iid) },
            Self::Nt(handle) => {
                let device1 = device
                    .cast::<ID3D11Device1>()
                    .map_err(|error| hr("ID3D11Device1", error))?;
                // SAFETY: handle is a live NT resource handle.
                unsafe { device1.open_shared_resource1(handle as isize, &mut iid) }
            }
        };
        opened
            .map_err(|error| hr("OpenSharedResource", error))?
            .ok_or_else(|| Failure::new("No opened resource"))?
            .cast()
            .map_err(|error| hr("ID3D11Texture2D", error))
    }
}

impl Drop for SharedHandle {
    fn drop(&mut self) {
        if let Self::Nt(handle) = *self {
            // SAFETY: CreateSharedHandle transferred the NT handle. Legacy handles are borrowed.
            unsafe { CloseHandle(handle) };
        }
    }
}

pub fn share(texture: &ComPtr<ID3D11Texture2D>, nt: bool) -> Result<SharedHandle> {
    if !nt {
        return texture
            .cast::<IDXGIResource>()
            .and_then(|resource| resource.get_shared_handle())
            .map(SharedHandle::Legacy)
            .map_err(|error| hr("GetSharedHandle", error));
    }
    let resource = qi(texture, "IDXGIResource1", RESOURCE1)?;
    let mut handle = std::ptr::null_mut();
    // SAFETY: queried IDXGIResource1, unnamed handle, default security attributes,
    // read/write shared resource access and a writable output handle.
    let code = unsafe {
        method!(
            resource,
            13,
            unsafe extern "system" fn(Raw, *const c_void, u32, *const u16, *mut HANDLE) -> i32
        )(
            resource.as_raw().cast(),
            null(),
            0x8000_0001,
            null(),
            &mut handle,
        )
    };
    check("CreateSharedHandle", code)?;
    Ok(SharedHandle::Nt(handle))
}

/// Holds ownership of a keyed resource while one device is using it.
pub struct Locked {
    mutex: ComPtr<IDXGIKeyedMutex>,
    next_key: u64,
    held: bool,
}

impl Locked {
    pub fn acquire(mutex: &ComPtr<IDXGIKeyedMutex>, key: u64, next_key: u64) -> Result<Self> {
        // SAFETY: live IDXGIKeyedMutex. Preserve WAIT_TIMEOUT, a positive value.
        let code = unsafe {
            method!(mutex, 8, unsafe extern "system" fn(Raw, u64, u32) -> i32)(
                mutex.as_raw().cast(),
                key,
                500,
            )
        };
        if code != 0 {
            return Err(hr("IDXGIKeyedMutex::AcquireSync", HResult(code as u32)));
        }
        Ok(Self {
            mutex: mutex.clone(),
            next_key,
            held: true,
        })
    }

    pub fn release(mut self) -> Result {
        self.held = false;
        self.mutex
            .release_sync(self.next_key)
            .map_err(|error| hr("ReleaseSync", error))
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        if self.held {
            let _ = self.mutex.release_sync(self.next_key);
        }
    }
}

pub struct Context(ComPtr<IUnknown>);

impl Context {
    pub fn new(device: &ID3D11Device) -> Result<Self> {
        let mut raw = 0;
        // SAFETY: returns an owned ID3D11DeviceContext into a pointer-sized output.
        unsafe { device.get_immediate_context(&mut raw) };
        // SAFETY: the returned pointer holds a counted reference.
        unsafe { ComPtr::from_raw(raw as *mut IUnknown) }
            .map(Self)
            .ok_or_else(|| Failure::new("No immediate context"))
    }

    /// Sends a complete D3D11 subresource, including both planes for NV12/P010.
    pub fn update(&self, texture: &ID3D11Texture2D, pitch: u32, bytes: &[u8]) {
        // SAFETY: the caller supplies a complete subresource buffer with the row pitch
        // used to construct it, from a texture created on this context's device.
        unsafe {
            method!(
                self.0,
                48,
                unsafe extern "system" fn(Raw, Raw, u32, *const c_void, *const u8, u32, u32)
            )(
                self.0.as_raw().cast(),
                texture.as_raw().cast(),
                0,
                null(),
                bytes.as_ptr(),
                pitch,
                0,
            );
        }
    }

    /// Copies a pre-filled texture with the same format and dimensions on this device.
    pub fn copy(&self, destination: &ID3D11Texture2D, source: &ID3D11Texture2D) {
        // SAFETY: both resources belong to this immediate context and have matching descriptors.
        unsafe {
            method!(self.0, 47, unsafe extern "system" fn(Raw, Raw, Raw))(
                self.0.as_raw().cast(),
                destination.as_raw().cast(),
                source.as_raw().cast(),
            );
        }
    }

    /// Releases bindings and submits deferred resource destruction. Call after EGL
    /// no longer owns the device state, or on the producer-only device.
    pub fn clear_and_flush(&self) {
        // SAFETY: this is ID3D11DeviceContext::ClearState on the immediate context.
        unsafe { method!(self.0, 110, unsafe extern "system" fn(Raw))(self.0.as_raw().cast()) };
        self.flush();
    }

    pub fn flush(&self) {
        // SAFETY: this is ID3D11DeviceContext::Flush on the immediate context.
        unsafe { method!(self.0, 111, unsafe extern "system" fn(Raw))(self.0.as_raw().cast()) };
    }

    pub fn begin(&self, query: &IUnknown) {
        // SAFETY: ID3D11DeviceContext::Begin, with a query created on this device.
        unsafe {
            method!(self.0, 27, unsafe extern "system" fn(Raw, Raw))(
                self.0.as_raw().cast(),
                query.as_raw().cast(),
            );
        }
    }

    pub fn end(&self, query: &IUnknown) {
        // SAFETY: ID3D11DeviceContext::End, with a query created on this device.
        unsafe {
            method!(self.0, 28, unsafe extern "system" fn(Raw, Raw))(
                self.0.as_raw().cast(),
                query.as_raw().cast(),
            );
        }
    }

    fn wait<T>(&self, query: &IUnknown, result: &mut T) -> Result {
        self.flush();
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            // SAFETY: caller supplies the SDK result type for this completed query.
            let code = unsafe {
                method!(
                    self.0,
                    29,
                    unsafe extern "system" fn(Raw, Raw, Raw, u32, u32) -> i32
                )(
                    self.0.as_raw().cast(),
                    query.as_raw().cast(),
                    std::ptr::from_mut(result).cast(),
                    std::mem::size_of::<T>() as u32,
                    1,
                )
            };
            if query_ready(code)? {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(Failure::new("D3D11 query timed out"));
            }
            std::thread::yield_now();
        }
    }

    /// A completed producer EVENT provides ordering for a legacy shared texture.
    pub fn wait_for_write(&self, event: &IUnknown) -> Result {
        self.end(event);
        self.wait(event, &mut 0i32)
    }
}

pub fn query(device: &ID3D11Device, kind: u32) -> Result<ComPtr<IUnknown>> {
    let desc = [kind, 0u32]; // D3D11_QUERY_DESC
                             // The descriptor lives through the call.
    device
        .create_query(desc.as_ptr() as isize)
        .map_err(|error| hr("CreateQuery", error))?
        .ok_or_else(|| Failure::new("No D3D11 query returned"))
}

pub struct Timer {
    context: Context,
    disjoint: ComPtr<IUnknown>,
    start: ComPtr<IUnknown>,
    stop: ComPtr<IUnknown>,
}

impl Timer {
    pub fn new(device: &ID3D11Device) -> Result<Self> {
        Ok(Self {
            context: Context::new(device)?,
            disjoint: query(device, 3)?,
            start: query(device, 2)?,
            stop: query(device, 2)?,
        })
    }

    pub fn start(&self) {
        self.context.begin(&self.disjoint);
        self.context.end(&self.start);
    }

    pub fn stop(&self) {
        self.context.end(&self.stop);
        self.context.end(&self.disjoint);
    }

    pub fn elapsed_ms(&self) -> Result<Option<f64>> {
        #[repr(C)]
        struct Disjoint {
            frequency: u64,
            disjoint: i32,
        }
        let mut info = Disjoint {
            frequency: 0,
            disjoint: 0,
        };
        self.context.wait(&self.disjoint, &mut info)?;
        if info.disjoint != 0 || info.frequency == 0 {
            return Ok(None);
        }
        let (mut start, mut stop) = (0u64, 0u64);
        self.context.wait(&self.start, &mut start)?;
        self.context.wait(&self.stop, &mut stop)?;
        Ok(stop
            .checked_sub(start)
            .map(|ticks| ticks as f64 * 1000.0 / info.frequency as f64))
    }
}
