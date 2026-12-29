//! What the results depend on: the console, its system version and the memory limit.

use crate::com::{create, entry_point, HResultContext, Present, Raw};
use crate::dxgi;
use crate::interop::IAnalyticsInfoStatics;
use crate::results::{check, nested, Result};
use crate::stage::Stage;
use ferroui_microcom::{ComPtr, Guid, Interface};
use ferroui_win32::win_rt::HStringInterop;
use serde_json::{json, Value};

pub fn describe(stage: &Stage, values: &mut Value) -> Result {
    values["app_memory_limit_bytes"] = json!(ferroui_uwp::app_memory_usage_limit());
    values["window_size_px"] = json!([stage.size.0, stage.size.1]);
    stage.step("GetGamingDeviceModelInformation");
    values["console"] = nested(console_model());
    stage.step("Windows.System.Profile.AnalyticsInfo");
    values["system"] = nested(system_version());
    stage.step("IDXGIFactory1::EnumAdapters1");
    let adapters = dxgi::adapters()?;
    values["adapters"] = adapters
        .iter()
        .map(|adapter| nested(dxgi::describe(adapter)))
        .collect();
    Ok(())
}

/// GAMING_DEVICE_DEVICE_ID of gamingdeviceinformation.h.
const MODELS: [(u32, &str); 7] = [
    (0x768B_AE26, "Xbox One"),
    (0x2A73_61D9, "Xbox One S"),
    (0x5AD6_17C7, "Xbox One X"),
    (0x10F7_CDE3, "Xbox One X devkit"),
    (0x1D27_FABB, "Xbox Series S"),
    (0x2F7A_3DFF, "Xbox Series X"),
    (0xDE8A_5661, "Xbox Series X devkit"),
];

fn console_model() -> Result<Value> {
    type GetModel = unsafe extern "system" fn(*mut [u32; 2]) -> i32;
    let library = "api-ms-win-gaming-deviceinformation-l1-1-0.dll";
    let mut information = [0u32; 2]; // GAMING_DEVICE_MODEL_INFORMATION: the vendor and the device
                                     // SAFETY: the signature of the entry point, and room for its structure.
    let code = unsafe {
        let entry: GetModel = entry_point(library, c"GetGamingDeviceModelInformation")?;
        entry(&mut information)
    };
    check("GetGamingDeviceModelInformation", code)?;
    let [vendor, device] = information;
    let model = MODELS
        .iter()
        .find(|(id, _)| *id == device)
        .map_or("unknown", |(_, name)| name);
    Ok(
        json!({"model": model, "vendor_id": format!("0x{vendor:08X}"), "device_id": format!("0x{device:08X}")}),
    )
}

fn system_version() -> Result<Value> {
    type GetFactory = unsafe extern "system" fn(isize, *const Guid, *mut Raw) -> i32;
    let class = "Windows.System.Profile.AnalyticsInfo";
    let name = HStringInterop::new(Some(class)).call("WindowsCreateString")?;
    // SAFETY: the signature of RoGetActivationFactory, with a string and an identifier that live
    // through the call.
    let statics: ComPtr<IAnalyticsInfoStatics> = unsafe {
        let entry: GetFactory = entry_point("combase.dll", c"RoGetActivationFactory")?;
        let iid = IAnalyticsInfoStatics::IID;
        create("RoGetActivationFactory(AnalyticsInfo)", |out| {
            entry(name.handle(), &iid, out)
        })?
    };
    let version = statics
        .version_info()
        .call("AnalyticsInfo.VersionInfo")?
        .present("AnalyticsInfo.VersionInfo")?;
    let text = |handle| {
        HStringInterop::from_handle(handle, true)
            .value()
            .unwrap_or_default()
    };
    let family = text(
        version
            .device_family()
            .call("AnalyticsVersionInfo.DeviceFamily")?,
    );
    let packed = text(
        version
            .device_family_version()
            .call("AnalyticsVersionInfo.DeviceFamilyVersion")?,
    );
    Ok(
        json!({"device_family": family, "version": packed.parse().map(dotted_version).unwrap_or(packed)}),
    )
}

/// The four 16-bit parts of a version number.
fn dotted_version(packed: u64) -> String {
    [48, 32, 16, 0]
        .map(|shift| (packed >> shift & 0xFFFF).to_string())
        .join(".")
}
