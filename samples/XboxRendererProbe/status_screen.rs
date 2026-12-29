//! The progress on the screen: one cell per case, and one colour for the whole run at the end.
//!
//! A `CoreWindow` holds one swap chain at a time, so the chain exists only between the cases.

use crate::com::{create, guid, method, Raw};
use crate::d3d11::{components, Device, LEVELS};
use crate::dxgi;
use crate::pixels::Rgba;
use crate::results::Result;
use crate::stage::Stage;
use ferroui_microcom::{ComPtr, IUnknown, Interface};
use ferroui_win32::direct_x::{ID3D11Device, ID3D11Texture2D, IDXGISwapChain1};
use std::time::{Duration, Instant};

const DEVICE_CONTEXT1: &str = "bb2c6faa-b5fb-4082-8e6b-388b8cfa90e1";
const BACKGROUND: Rgba = [15, 18, 25, 255];
pub const ALL_ENDED: Rgba = [20, 160, 70, 255];
pub const A_CASE_CRASHED: Rgba = [255, 176, 0, 255];
const COLUMNS: i32 = 9;

/// The colour of a case, from its status in the result file.
fn cell_colour(status: Option<&str>) -> Rgba {
    match status {
        None => [70, 75, 85, 255],
        Some("ok") => ALL_ENDED,
        Some("started") => [40, 110, 230, 255],
        Some("unsupported") => [235, 220, 60, 255],
        Some("crashed") => [220, 40, 200, 255],
        Some(_) => [215, 45, 45, 255],
    }
}

pub struct StatusScreen {
    device: Device,
}

impl StatusScreen {
    pub fn new() -> Result<Self> {
        Ok(Self {
            device: Device::create(&LEVELS.map(|(_, level)| level))?,
        })
    }

    pub fn device(&self) -> &ComPtr<ID3D11Device> {
        &self.device.object
    }

    /// Shows the cells for a moment and releases the window.
    pub fn show_progress(&self, stage: &Stage, statuses: &[Option<String>]) -> Result {
        let shown = self.chain(stage, BACKGROUND, statuses).and_then(|chain| {
            dxgi::present(&chain)?;
            let end = Instant::now() + Duration::from_millis(80);
            while Instant::now() < end {
                stage.pump()?;
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(())
        });
        self.device.context()?.clear_state_and_flush();
        shown
    }

    /// A chain with one colour, which stays on the screen as long as it lives.
    pub fn show_colour(&self, stage: &Stage, colour: Rgba) -> Result<ComPtr<IDXGISwapChain1>> {
        let chain = self.chain(stage, colour, &[])?;
        dxgi::present(&chain)?;
        Ok(chain)
    }

    fn chain(
        &self,
        stage: &Stage,
        background: Rgba,
        statuses: &[Option<String>],
    ) -> Result<ComPtr<IDXGISwapChain1>> {
        let chain = dxgi::window_chain(&*self.device.factory()?, &self.device.object, stage)?;
        let view = self
            .device
            .target_view(&*dxgi::buffer::<ID3D11Texture2D>(&chain, 0)?)?;
        let context = self.device.context()?;
        context.clear(&view, background);
        let iid = guid(DEVICE_CONTEXT1);
        // SAFETY: a live object, an identifier of this frame and the place of one pointer.
        let context1: ComPtr<IUnknown> = unsafe {
            create("ID3D11DeviceContext1", |out| {
                context.0.query_interface_raw(&iid, out) as i32
            })?
        };
        for (index, status) in statuses.iter().enumerate() {
            type ClearView =
                unsafe extern "system" fn(Raw, Raw, *const [f32; 4], *const [i32; 4], u32);
            let colour = components(cell_colour(status.as_deref()));
            let area = cell(stage.size, index as i32, statuses.len() as i32);
            // SAFETY: slot 132 of ID3D11DeviceContext1 (ClearView) with one rectangle.
            unsafe {
                method!(context1, 132, ClearView)(
                    context1.as_raw().cast(),
                    view.as_raw().cast(),
                    &colour,
                    &area,
                    1,
                );
            }
        }
        Ok(chain)
    }
}

/// Left, top, right and bottom of a cell, inside the part of the screen every television shows.
fn cell((width, height): (u32, u32), index: i32, count: i32) -> [i32; 4] {
    let (width, height) = (width as i32, height as i32);
    let rows = (count + COLUMNS - 1) / COLUMNS;
    let (cell_width, cell_height) = (width * 8 / 10 / COLUMNS, height * 8 / 10 / rows.max(4));
    let left = width / 10 + index % COLUMNS * cell_width;
    let top = height / 10 + index / COLUMNS * cell_height;
    let gap = cell_width / 12;
    [
        left + gap,
        top + gap,
        left + cell_width - gap,
        top + cell_height - gap,
    ]
}
