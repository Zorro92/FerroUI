//! Direct3D 12, loaded at run time: devices at one feature level, clears of a swap chain and
//! readback.

use crate::com::{create, entry_point, guid, method, query, Raw};
use crate::d3d11::components;
use crate::dxgi::{self, BGRA8, BUFFERS};
use crate::pixels::{check_solid, Pixels, Rgba};
use crate::results::{check, nested, Failure, Result};
use crate::stage::{Stage, FRAMES};
use ferroui_microcom::{ComPtr, Guid, IUnknown, Interface};
use ferroui_win32::direct_x::{IDXGIAdapter1, IDXGISwapChain1};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const DEVICE: &str = "189819f1-1db6-4b57-be54-1821339b85f7";
const COMMAND_QUEUE: &str = "0ec870a6-5d7e-4c22-8cfc-5baae07616ed";
const COMMAND_ALLOCATOR: &str = "6102dee4-af59-4b09-b999-b44d73f09b24";
const GRAPHICS_COMMAND_LIST: &str = "5b160d0f-ac1b-4185-8ba8-b3ae42a5a455";
const DESCRIPTOR_HEAP: &str = "8efb471d-616c-4f49-90f7-127bb763fa51";
const RESOURCE: &str = "696442be-a72e-4059-bc79-5b5c98040fad";
const FENCE: &str = "0a753dcf-c4d8-4b91-adf6-be5a60d95a76";
const SWAP_CHAIN3: &str = "94d99bdb-f1f8-4ab0-b236-7da0170edab1";

/// D3D_FEATURE_LEVEL, the levels the probe asks for.
pub const LEVELS: [(&str, u32); 4] = [
    ("11_0", 0xB000),
    ("11_1", 0xB100),
    ("12_0", 0xC000),
    ("12_1", 0xC100),
];

pub struct Device(ComPtr<IUnknown>);

impl Device {
    pub fn create(adapter: &IDXGIAdapter1, level: u32) -> Result<Self> {
        type Create = unsafe extern "system" fn(Raw, u32, *const Guid, *mut Raw) -> i32;
        // SAFETY: the signature of D3D12CreateDevice.
        let entry: Create = unsafe { entry_point("d3d12.dll", c"D3D12CreateDevice")? };
        // SAFETY: a live adapter, and an identifier and a pointer that live through the call.
        unsafe {
            create("D3D12CreateDevice", |out| {
                entry(adapter.as_raw().cast(), level, &guid(DEVICE), out)
            })
        }
        .map(Self)
    }

    fn feature<T>(&self, name: &str, feature: u32, data: &mut T) -> Result {
        // SAFETY: slot 13 of ID3D12Device (CheckFeatureSupport); each caller passes the structure
        // of the feature, whose size is stated.
        let code = unsafe {
            method!(
                self.0,
                13,
                unsafe extern "system" fn(Raw, u32, Raw, u32) -> i32
            )(
                self.0.as_raw().cast(),
                feature,
                std::ptr::from_mut(data).cast(),
                size_of::<T>() as u32,
            )
        };
        check(name, code)
    }

    /// D3D12_FEATURE_FEATURE_LEVELS: the highest of the requested levels.
    fn highest_level(&self) -> Result<String> {
        #[repr(C)]
        struct Levels {
            count: u32,
            requested: *const u32,
            highest: u32,
        }
        let requested = [0xB000, 0xB100, 0xC000, 0xC100, 0xC200];
        let mut data = Levels {
            count: requested.len() as u32,
            requested: requested.as_ptr(),
            highest: 0,
        };
        self.feature("CheckFeatureSupport(FEATURE_LEVELS)", 2, &mut data)?;
        Ok(format!(
            "{}_{}",
            data.highest >> 12,
            data.highest >> 8 & 0xF
        ))
    }

    /// D3D12_FEATURE_SHADER_MODEL. A runtime rejects a model it does not know, so the highest one
    /// is asked for first.
    fn highest_shader_model(&self) -> Result<String> {
        let mut last = Ok(());
        for asked in (0x60..=0x69).rev().chain([0x51]) {
            let mut model = asked;
            last = self.feature("CheckFeatureSupport(SHADER_MODEL)", 7, &mut model);
            if last.is_ok() {
                return Ok(format!("{}_{}", model >> 4, model & 0xF));
            }
        }
        last.map(|()| String::new())
    }

    fn root_signature_version(&self) -> Result<&'static str> {
        let mut version = 2u32; // D3D_ROOT_SIGNATURE_VERSION_1_1
        self.feature("CheckFeatureSupport(ROOT_SIGNATURE)", 12, &mut version)?;
        Ok(if version >= 2 { "1.1" } else { "1.0" })
    }

    /// D3D12_FEATURE_D3D12_OPTIONS, fifteen 32-bit members.
    fn options(&self) -> Result<Value> {
        let mut options = [0u32; 15];
        self.feature("CheckFeatureSupport(D3D12_OPTIONS)", 0, &mut options)?;
        Ok(json!({
            "tiled_resources_tier": options[3],
            "resource_binding_tier": options[4],
            "rasterizer_ordered_views": options[7] != 0,
            "conservative_rasterization_tier": options[8],
            "resource_heap_tier": options[14],
        }))
    }

    /// D3D12_FEATURE_ARCHITECTURE of node 0.
    fn architecture(&self) -> Result<Value> {
        let mut data = [0u32; 4];
        self.feature("CheckFeatureSupport(ARCHITECTURE)", 1, &mut data)?;
        Ok(
            json!({"tile_based": data[1] != 0, "unified_memory": data[2] != 0, "cache_coherent": data[3] != 0}),
        )
    }

    /// Creates an object with a method of the shape (description, identifier, result).
    ///
    /// # Safety
    /// `slot` must be such a method of ID3D12Device, `T` its description, and `iid` one of the
    /// interfaces of the object it creates.
    unsafe fn create_object<T>(
        &self,
        name: &str,
        slot: usize,
        desc: &T,
        iid: &str,
    ) -> Result<ComPtr<IUnknown>> {
        type Create<T> = unsafe extern "system" fn(Raw, *const T, *const Guid, *mut Raw) -> i32;
        // SAFETY: the contract of this function.
        unsafe {
            create(name, |out| {
                method!(self.0, slot, Create<T>)(self.0.as_raw().cast(), desc, &guid(iid), out)
            })
        }
    }

    pub fn queue(&self) -> Result<ComPtr<IUnknown>> {
        // D3D12_COMMAND_QUEUE_DESC: the type (direct), the priority, the flags and the node mask.
        // SAFETY: slot 8 (CreateCommandQueue).
        unsafe {
            self.create_object(
                "ID3D12Device::CreateCommandQueue",
                8,
                &[0u32; 4],
                COMMAND_QUEUE,
            )
        }
    }

    /// A buffer of `bytes` the processor can read what the graphics processor copied to.
    fn readback_buffer(&self, bytes: u64) -> Result<ComPtr<IUnknown>> {
        let heap = [3u32, 0, 0, 0, 0]; // D3D12_HEAP_PROPERTIES of D3D12_HEAP_TYPE_READBACK
        let desc = ResourceDesc {
            dimension: 1, // D3D12_RESOURCE_DIMENSION_BUFFER
            alignment: 0,
            width: bytes,
            height: 1,
            depth_or_array_size: 1,
            mip_levels: 1,
            format: 0,
            sample_count: 1,
            sample_quality: 0,
            layout: 1, // D3D12_TEXTURE_LAYOUT_ROW_MAJOR
            flags: 0,
        };
        type Create = unsafe extern "system" fn(
            Raw,
            *const [u32; 5],
            u32,
            *const ResourceDesc,
            u32,
            *const std::ffi::c_void,
            *const Guid,
            *mut Raw,
        ) -> i32;
        // SAFETY: slot 27 (CreateCommittedResource); the descriptions live through the call.
        unsafe {
            create("ID3D12Device::CreateCommittedResource", |out| {
                let this = self.0.as_raw().cast();
                method!(self.0, 27, Create)(
                    this,
                    &heap,
                    0,
                    &desc,
                    COPY_DEST,
                    std::ptr::null(),
                    &guid(RESOURCE),
                    out,
                )
            })
        }
    }

    /// The reason the device was removed, or `error`.
    fn explain(&self, error: Failure) -> Failure {
        // SAFETY: slot 37 (GetDeviceRemovedReason).
        let code = unsafe {
            method!(self.0, 37, unsafe extern "system" fn(Raw) -> i32)(self.0.as_raw().cast())
        };
        if code >= 0 {
            return error;
        }
        Failure::hresult(
            format!("{}; then GetDeviceRemovedReason", error.detail),
            code as u32,
        )
    }
}

const PRESENT: u32 = 0;
const RENDER_TARGET: u32 = 4;
const COPY_DEST: u32 = 0x400;
const COPY_SOURCE: u32 = 0x800;

/// D3D12_RESOURCE_DESC.
#[repr(C)]
struct ResourceDesc {
    dimension: u32,
    alignment: u64,
    width: u64,
    height: u32,
    depth_or_array_size: u16,
    mip_levels: u16,
    format: u32,
    sample_count: u32,
    sample_quality: u32,
    layout: u32,
    flags: u32,
}

/// D3D12_RESOURCE_BARRIER of a transition.
#[repr(C)]
struct Transition {
    kind: u32,
    flags: u32,
    resource: Raw,
    subresource: u32,
    before: u32,
    after: u32,
}

/// D3D12_TEXTURE_COPY_LOCATION: a subresource (of index `offset`, zero) or a place in a buffer.
#[repr(C)]
struct CopyLocation {
    resource: Raw,
    kind: u32,
    offset: u64,
    format: u32,
    width: u32,
    height: u32,
    depth: u32,
    row_pitch: u32,
}

const _: () = {
    assert!(size_of::<ResourceDesc>() == 56 && std::mem::offset_of!(ResourceDesc, format) == 32);
    assert!(size_of::<Transition>() == 32 && std::mem::offset_of!(Transition, resource) == 8);
    assert!(size_of::<CopyLocation>() == 48 && std::mem::offset_of!(CopyLocation, offset) == 16);
};

/// Whether one feature level gives a device, and what the device supports.
pub fn check_level(level: u32, stage: &Stage, values: &mut Value) -> Result {
    let adapter = dxgi::first_adapter()?;
    values["adapter"] = nested(dxgi::describe(&adapter));
    stage.step("D3D12CreateDevice");
    let device = Device::create(&adapter, level)?;
    stage.step("ID3D12Device::CheckFeatureSupport");
    values["highest_feature_level"] = nested(device.highest_level().map(|level| json!(level)));
    values["highest_shader_model"] =
        nested(device.highest_shader_model().map(|model| json!(model)));
    values["root_signature_version"] = nested(
        device
            .root_signature_version()
            .map(|version| json!(version)),
    );
    values["options"] = nested(device.options());
    values["architecture"] = nested(device.architecture());
    stage.step("ID3D12Device::CreateCommandQueue");
    device.queue().map(drop)
}

const COLOUR: Rgba = [200, 90, 30, 255];

/// Clears and presents a chain on the window.
pub fn present_to_window(stage: &Stage, values: &mut Value) -> Result {
    let (device, queue) = device_and_queue(stage, values)?;
    let chain = dxgi::window_chain(&*dxgi::factory()?, &queue, stage)?;
    present_clears(stage, &device, &queue, &chain, COLOUR, values)
}

pub fn device_and_queue(stage: &Stage, values: &mut Value) -> Result<(Device, ComPtr<IUnknown>)> {
    let adapter = dxgi::first_adapter()?;
    values["adapter"] = nested(dxgi::describe(&adapter));
    stage.step("D3D12CreateDevice");
    let device = Device::create(&adapter, LEVELS[0].1)?;
    let queue = device.queue()?;
    Ok((device, queue))
}

/// Presents frames of one colour and reads a pixel of the last one back.
pub fn present_clears(
    stage: &Stage,
    device: &Device,
    queue: &ComPtr<IUnknown>,
    chain: &IDXGISwapChain1,
    colour: Rgba,
    values: &mut Value,
) -> Result {
    let mut recorder = Recorder::new(device, queue)?;
    let result = recorder.present_clears(stage, chain, colour, values);
    // The graphics processor must be done with the buffers before the chain is released.
    let idle = recorder.wait_until_idle();
    result.and(idle).map_err(|error| device.explain(error))
}

/// Records one frame at a time and waits for it, which needs one allocator only.
struct Recorder<'a> {
    device: &'a Device,
    queue: &'a ComPtr<IUnknown>,
    allocator: ComPtr<IUnknown>,
    list: ComPtr<IUnknown>,
    views: ComPtr<IUnknown>,
    fence: ComPtr<IUnknown>,
    fence_value: u64,
}

impl<'a> Recorder<'a> {
    fn new(device: &'a Device, queue: &'a ComPtr<IUnknown>) -> Result<Self> {
        const DIRECT: u32 = 0; // D3D12_COMMAND_LIST_TYPE_DIRECT
        type CreateAllocator = unsafe extern "system" fn(Raw, u32, *const Guid, *mut Raw) -> i32;
        type CreateList =
            unsafe extern "system" fn(Raw, u32, u32, Raw, Raw, *const Guid, *mut Raw) -> i32;
        type CreateFence = unsafe extern "system" fn(Raw, u64, u32, *const Guid, *mut Raw) -> i32;
        let object = &device.0;
        let this = object.as_raw().cast();
        // SAFETY: slots 9 (CreateCommandAllocator), 12 (CreateCommandList), 14
        // (CreateDescriptorHeap, D3D12_DESCRIPTOR_HEAP_DESC: type RTV, count, flags, node mask) and
        // 36 (CreateFence) of ID3D12Device.
        unsafe {
            let allocator = create::<IUnknown>("ID3D12Device::CreateCommandAllocator", |out| {
                method!(object, 9, CreateAllocator)(this, DIRECT, &guid(COMMAND_ALLOCATOR), out)
            })?;
            let list = create::<IUnknown>("ID3D12Device::CreateCommandList", |out| {
                let (allocator, iid) = (allocator.as_raw().cast(), guid(GRAPHICS_COMMAND_LIST));
                method!(object, 12, CreateList)(
                    this,
                    0,
                    DIRECT,
                    allocator,
                    std::ptr::null_mut(),
                    &iid,
                    out,
                )
            })?;
            let heap = [2u32, BUFFERS, 0, 0];
            let views = device.create_object(
                "ID3D12Device::CreateDescriptorHeap",
                14,
                &heap,
                DESCRIPTOR_HEAP,
            )?;
            let fence = create("ID3D12Device::CreateFence", |out| {
                method!(object, 36, CreateFence)(this, 0, 0, &guid(FENCE), out)
            })?;
            let recorder = Self {
                device,
                queue,
                allocator,
                list,
                views,
                fence,
                fence_value: 0,
            };
            recorder.close()?; // A new list is open; every frame starts with a reset.
            Ok(recorder)
        }
    }

    fn present_clears(
        &mut self,
        stage: &Stage,
        chain: &IDXGISwapChain1,
        colour: Rgba,
        values: &mut Value,
    ) -> Result {
        let chain3 = query(chain, "IDXGISwapChain3", SWAP_CHAIN3)?;
        let buffers = (0..BUFFERS)
            .map(|index| self.buffer(chain, index))
            .collect::<Result<Vec<_>>>()?;
        let readback = self.device.readback_buffer(256)?;
        stage.step("ID3D12GraphicsCommandList::ClearRenderTargetView and IDXGISwapChain::Present");
        let start = Instant::now();
        for frame in 1..=FRAMES {
            // SAFETY: slot 36 of IDXGISwapChain3 (GetCurrentBackBufferIndex).
            let index = unsafe {
                method!(chain3, 36, unsafe extern "system" fn(Raw) -> u32)(chain3.as_raw().cast())
            } as usize;
            let (buffer, view) = &buffers[index];
            let copy = (frame == FRAMES).then_some(&readback);
            self.record_frame(buffer, *view, colour, stage.size, copy)?;
            self.execute();
            dxgi::present(chain)?;
            self.wait_until_idle()?;
            stage.pump()?;
        }
        values["present"] = dxgi::frame_times(start, FRAMES);
        stage.step("Readback of the back buffer");
        check_solid(read_pixel(&readback)?, colour, values)
    }

    /// A buffer of the chain and the descriptor of its render target view.
    fn buffer(&self, chain: &IDXGISwapChain1, index: u32) -> Result<(ComPtr<IUnknown>, usize)> {
        let buffer = dxgi::buffer::<IUnknown>(chain, index)?;
        let buffer = query(&buffer, "ID3D12Resource", RESOURCE)?;
        let device = &self.device.0;
        // SAFETY: slot 9 of ID3D12DescriptorHeap (GetCPUDescriptorHandleForHeapStart), which
        // returns its structure through a pointer after `this`, as methods of C++ do; slots 15
        // (GetDescriptorHandleIncrementSize) and 20 (CreateRenderTargetView) of ID3D12Device. The
        // heap has a descriptor for each buffer.
        let view = unsafe {
            let mut start = 0usize;
            method!(
                self.views,
                9,
                unsafe extern "system" fn(Raw, *mut usize) -> *mut usize
            )(self.views.as_raw().cast(), &mut start);
            let size = method!(device, 15, unsafe extern "system" fn(Raw, u32) -> u32)(
                device.as_raw().cast(),
                2,
            );
            let view = start + (index * size) as usize;
            method!(device, 20, unsafe extern "system" fn(Raw, Raw, Raw, usize))(
                device.as_raw().cast(),
                buffer.as_raw().cast(),
                std::ptr::null_mut(),
                view,
            );
            view
        };
        Ok((buffer, view))
    }

    fn record_frame(
        &self,
        buffer: &ComPtr<IUnknown>,
        view: usize,
        colour: Rgba,
        size: (u32, u32),
        copy_to: Option<&ComPtr<IUnknown>>,
    ) -> Result {
        type Clear = unsafe extern "system" fn(Raw, usize, *const [f32; 4], u32, Raw);
        let list = self.list.as_raw().cast();
        // SAFETY: slot 8 of ID3D12CommandAllocator (Reset), slots 10 (Reset) and 48
        // (ClearRenderTargetView) of ID3D12GraphicsCommandList. The previous frame is finished.
        unsafe {
            let allocator = self.allocator.as_raw().cast();
            let code = method!(self.allocator, 8, unsafe extern "system" fn(Raw) -> i32)(allocator);
            check("ID3D12CommandAllocator::Reset", code)?;
            type Reset = unsafe extern "system" fn(Raw, Raw, Raw) -> i32;
            let code = method!(self.list, 10, Reset)(list, allocator, std::ptr::null_mut());
            check("ID3D12GraphicsCommandList::Reset", code)?;
            self.transition(buffer, PRESENT, RENDER_TARGET);
            let colour = components(colour);
            method!(self.list, 48, Clear)(list, view, &colour, 0, std::ptr::null_mut());
        }
        if let Some(readback) = copy_to {
            self.transition(buffer, RENDER_TARGET, COPY_SOURCE);
            self.copy_middle_pixel(buffer, readback, size);
            self.transition(buffer, COPY_SOURCE, PRESENT);
        } else {
            self.transition(buffer, RENDER_TARGET, PRESENT);
        }
        self.close()
    }

    fn copy_middle_pixel(
        &self,
        from: &ComPtr<IUnknown>,
        to: &ComPtr<IUnknown>,
        (width, height): (u32, u32),
    ) {
        type Copy = unsafe extern "system" fn(
            Raw,
            *const CopyLocation,
            u32,
            u32,
            u32,
            *const CopyLocation,
            *const [u32; 6],
        );
        let source = CopyLocation {
            resource: from.as_raw().cast(),
            kind: 0, // D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX
            offset: 0,
            format: 0,
            width: 0,
            height: 0,
            depth: 0,
            row_pitch: 0,
        };
        let destination = CopyLocation {
            resource: to.as_raw().cast(),
            kind: 1, // D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT
            offset: 0,
            format: BGRA8.0 as u32,
            width: 1,
            height: 1,
            depth: 1,
            row_pitch: 256,
        };
        let (x, y) = (width / 2, height / 2);
        // SAFETY: slot 16 of ID3D12GraphicsCommandList (CopyTextureRegion); the area (left, top,
        // front, right, bottom, back) is one pixel of the source, and the buffer has room for it.
        unsafe {
            method!(self.list, 16, Copy)(
                self.list.as_raw().cast(),
                &destination,
                0,
                0,
                0,
                &source,
                &[x, y, 0, x + 1, y + 1, 1],
            );
        }
    }

    fn transition(&self, resource: &ComPtr<IUnknown>, before: u32, after: u32) {
        let barrier = Transition {
            kind: 0,
            flags: 0,
            resource: resource.as_raw().cast(),
            subresource: 0,
            before,
            after,
        };
        // SAFETY: slot 26 of ID3D12GraphicsCommandList (ResourceBarrier), one barrier.
        unsafe {
            method!(
                self.list,
                26,
                unsafe extern "system" fn(Raw, u32, *const Transition)
            )(self.list.as_raw().cast(), 1, &barrier);
        }
    }

    fn close(&self) -> Result {
        // SAFETY: slot 9 of ID3D12GraphicsCommandList (Close).
        let code = unsafe {
            method!(self.list, 9, unsafe extern "system" fn(Raw) -> i32)(self.list.as_raw().cast())
        };
        check("ID3D12GraphicsCommandList::Close", code)
    }

    fn execute(&self) {
        let lists = [self.list.as_raw().cast()];
        // SAFETY: slot 10 of ID3D12CommandQueue (ExecuteCommandLists), one closed list.
        unsafe {
            method!(
                self.queue,
                10,
                unsafe extern "system" fn(Raw, u32, *const Raw)
            )(self.queue.as_raw().cast(), 1, lists.as_ptr());
        }
    }

    fn wait_until_idle(&mut self) -> Result {
        self.fence_value += 1;
        // SAFETY: slot 14 of ID3D12CommandQueue (Signal), a fence of its device.
        let code = unsafe {
            method!(
                self.queue,
                14,
                unsafe extern "system" fn(Raw, Raw, u64) -> i32
            )(
                self.queue.as_raw().cast(),
                self.fence.as_raw().cast(),
                self.fence_value,
            )
        };
        check("ID3D12CommandQueue::Signal", code)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            // SAFETY: slot 8 of ID3D12Fence (GetCompletedValue), all ones for a removed device.
            let completed = unsafe {
                method!(self.fence, 8, unsafe extern "system" fn(Raw) -> u64)(
                    self.fence.as_raw().cast(),
                )
            };
            if completed == u64::MAX {
                return Err(Failure::new("The device was removed while a frame ran"));
            }
            if completed >= self.fence_value {
                return Ok(());
            }
            if Instant::now() > deadline {
                return Err(Failure::new("A frame did not finish within 5 seconds"));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// The first pixel of a readback buffer.
fn read_pixel(buffer: &ComPtr<IUnknown>) -> Result<Rgba> {
    let this = buffer.as_raw().cast();
    let mut data = std::ptr::null_mut::<u8>();
    // SAFETY: slots 8 (Map) and 9 (Unmap) of ID3D12Resource; the buffer holds at least one pixel
    // and is read while it is mapped.
    unsafe {
        type Map =
            unsafe extern "system" fn(Raw, u32, *const std::ffi::c_void, *mut *mut u8) -> i32;
        let code = method!(buffer, 8, Map)(this, 0, std::ptr::null(), &mut data);
        check("ID3D12Resource::Map", code)?;
        let pixels = Pixels::from_rows(std::slice::from_raw_parts(data, 4), 4, (1, 1), true);
        method!(
            buffer,
            9,
            unsafe extern "system" fn(Raw, u32, *const std::ffi::c_void)
        )(this, 0, std::ptr::null());
        Ok(pixels.at(0, 0))
    }
}
