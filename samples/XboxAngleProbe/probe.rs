//! Coordinates Phase A. Each case saves its outcome before the next one starts.

use crate::angle::{Display, Graphics};
use crate::d3d::{self, Device};
use crate::external::{self, Case, Route};
use crate::presentation::{self, Hdmi};
use crate::results::{record, Failure, Result};
use crate::upload::{self, Pixels};
use ferroui_microcom::{ComPtr, HResult};
use ferroui_uwp::{
    app_memory_usage, app_memory_usage_limit, local_state, log_info, trim_graphics_device,
    RawWindow,
};
use ferroui_win32::direct_x::{DirectXUnmanagedMethods, IDXGIAdapter1};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

const SIZES: [(u32, u32); 2] = [(1920, 1080), (3840, 2160)];
const HOLD: Duration = Duration::from_secs(3);
const RESTORE: Duration = Duration::from_secs(2);

pub fn checkpoint(window: &RawWindow) -> Result {
    if window
        .checkpoint()
        .map_err(|error| d3d::hr("CoreDispatcher.ProcessEvents", error))?
    {
        Ok(())
    } else {
        Err(Failure {
            status: "interrupted",
            ..Failure::new("Back, suspension or exit")
        })
    }
}

pub fn nested(result: Result<Value>) -> Value {
    match result {
        Ok(value) => value,
        Err(error) => record("operation", json!({}), json!({}), Err(error)),
    }
}

struct Report {
    file: Option<PathBuf>,
    records: Vec<Value>,
}

impl Report {
    fn new() -> Self {
        Self {
            file: local_state().map(|folder| folder.join("angle-probe-results.json")),
            records: Vec::new(),
        }
    }

    fn add(&mut self, name: &str, parameters: Value, measurements: Value, result: Result) {
        let row = record(name, parameters, measurements, result);
        log_info(&format!(
            "{name} {} {} {}",
            row["status"], row["parameters"], row["detail"]
        ));
        self.records.push(row);
        if let Err(error) = self.save() {
            log_info(&format!("angle-probe-results.json write failed: {error}"));
        }
    }

    fn save(&self) -> std::io::Result<()> {
        let Some(path) = &self.file else {
            return Err(std::io::Error::other("Package LocalState is unavailable"));
        };
        let temp = path.with_extension("json.tmp");
        {
            let file = std::fs::File::create(&temp)?;
            serde_json::to_writer_pretty(&file, &self.records)?;
            file.sync_all()?;
        }
        std::fs::rename(temp, path)
    }

    fn case(&mut self, name: &str, parameters: Value, run: impl FnOnce(&mut Value) -> Result) {
        let mut values = json!({});
        let result = run(&mut values);
        self.add(name, parameters, values, result);
    }
}

struct Memory {
    app: Option<u64>,
    video: Value,
}

impl Memory {
    fn sample(adapter: Option<&IDXGIAdapter1>) -> Self {
        Self {
            app: app_memory_usage(),
            video: nested(d3d::video_memory(adapter)),
        }
    }

    fn report(&self, stage: &str, previous: &Self, initial: &Self, report: &mut Report) {
        let delta = |new: Option<u64>, before: Option<u64>| {
            new.zip(before)
                .map(|(new, before)| i128::from(new) - i128::from(before))
        };
        let usage = |memory: &Self, segment: &str| memory.video[segment]["usage_bytes"].as_u64();
        report.add("memory", json!({"stage": stage}), json!({
            "app_usage_bytes": self.app,
            "app_limit_bytes": app_memory_usage_limit(),
            "dxgi": self.video,
            "app_delta_previous_bytes": delta(self.app, previous.app),
            "app_delta_start_bytes": delta(self.app, initial.app),
            "local_delta_previous_bytes": delta(usage(self, "local"), usage(previous, "local")),
            "non_local_delta_previous_bytes": delta(usage(self, "non_local"), usage(previous, "non_local")),
            "local_delta_start_bytes": delta(usage(self, "local"), usage(initial, "local")),
            "non_local_delta_start_bytes": delta(usage(self, "non_local"), usage(initial, "non_local"))
        }), Ok(()));
    }
}

fn initial_adapter() -> Option<ComPtr<IDXGIAdapter1>> {
    let factory = DirectXUnmanagedMethods::create_dxgi_factory1()
        .ok()
        .flatten()?;
    let mut raw = std::ptr::null_mut();
    // SAFETY: EnumAdapters1 transfers a reference of IDXGIAdapter1 to raw.
    let code = unsafe { factory.enum_adapters1(0, &mut raw) };
    if code < 0 {
        return None;
    }
    // SAFETY: the first adapter was returned as a counted reference.
    unsafe { ComPtr::from_raw(raw.cast()) }
}

pub fn run(window: RawWindow) -> std::result::Result<(), HResult> {
    let mut report = Report::new();
    if let Err(error) = run_cases(&window, &mut report) {
        report.add("probe_initialization", json!({}), json!({}), Err(error));
        while !window.exiting() {
            window.checkpoint()?;
            thread::sleep(Duration::from_millis(20));
        }
    }
    log_info("ANGLE probe exiting");
    Ok(())
}

fn restore(hdmi: &Hdmi) {
    if let Err(error) = hdmi.restore(RESTORE) {
        log_info(&format!(
            "HDMI restore: {} ({:?})",
            error.detail, error.hresult
        ));
    }
}

fn run_cases(window: &RawWindow, report: &mut Report) -> Result {
    // Capture process memory before loading ANGLE or creating any D3D device.
    let start_app = app_memory_usage();
    let adapter = initial_adapter();
    let start = Memory {
        app: start_app,
        video: nested(d3d::video_memory(adapter.as_deref())),
    };
    start.report("process_start_before_graphics", &start, &start, report);

    let device = Device::create(adapter.as_deref())?;
    let after_device = Memory::sample(Some(&device.adapter));
    after_device.report("after_d3d11_device", &start, &start, report);
    let trim = device.object.clone();
    window.set_cleanup(move |suspending| {
        if suspending {
            trim_graphics_device(&trim);
        }
    });

    let display = Display::new(&device.object)?;
    let after_egl = Memory::sample(Some(&device.adapter));
    after_egl.report("after_egl_initialize", &after_device, &start, report);
    let gfx = Graphics::new(&display)?;
    report.case(
        "capabilities",
        json!({ "renderer": "ANGLE D3D11" }),
        |values| {
            *values = gfx.capabilities();
            values["d3d11"] = nested(device.description());
            values["dxgi_video_memory"] = nested(d3d::video_memory(Some(&device.adapter)));
            values["app_memory_limit_bytes"] = json!(app_memory_usage_limit());
            Ok(())
        },
    );

    let size = window.pixel_size();
    let native_size = (size.0 as u32, size.1 as u32);
    let mut startup = None;
    report.case(
        "first_present",
        json!({ "width_px": size.0, "height_px": size.1 }),
        |values| {
            startup = Some(presentation::pattern(
                &gfx,
                &device,
                window,
                "first present",
                values,
            )?);
            Ok(())
        },
    );
    let after_present = Memory::sample(Some(&device.adapter));
    after_present.report(
        "after_context_and_first_present_attempt",
        &after_egl,
        &start,
        report,
    );
    drop(startup);
    d3d::Context::new(&device.object)?.flush();

    let mut programs = Vec::new();
    report.case("memory_programs", json!({ "requested_programs": 20 }), |values| {
        for index in 0..20 {
            checkpoint(window)?;
            programs.push(gfx.program(&format!(
                "precision mediump float; void main() {{ gl_FragColor = vec4({index}.0 / 20.0, 0.0, 0.0, 1.0); }}"
            ))?);
            values["linked_programs"] = json!(programs.len());
        }
        gfx.finish();
        Ok(())
    });
    let after_programs = Memory::sample(Some(&device.adapter));
    after_programs.report("after_program_compile", &after_present, &start, report);

    let hdmi = Hdmi::new().map(Rc::new);
    let mut hdr_mode = None;
    match &hdmi {
        Ok(hdmi) => report.case("display_hdmi", json!({}), |values| {
            hdr_mode = hdmi.inspect(values)?;
            Ok(())
        }),
        Err(error) => report.add(
            "display_hdmi",
            json!({}),
            json!({"display_hdr": "unsupported"}),
            Err(Failure {
                status: "unsupported",
                detail: error.detail.clone(),
                ..*error
            }),
        ),
    }

    let decoder = Device::create(Some(&device.adapter)).map(Rc::new);
    report.case("decoder_device", json!({}), |values| match &decoder {
        Ok(decoder) => {
            *values = decoder.description()?;
            Ok(())
        }
        Err(error) => Err(Failure {
            detail: error.detail.clone(),
            ..*error
        }),
    });
    let hdmi_cleanup = hdmi.as_ref().ok().cloned();
    let trim = device.object.clone();
    let decoder_trim = decoder.as_ref().ok().map(Rc::downgrade);
    window.set_cleanup(move |suspending| {
        if let Some(hdmi) = &hdmi_cleanup {
            restore(hdmi);
        }
        if suspending {
            trim_graphics_device(&trim);
            if let Some(decoder) = decoder_trim.as_ref().and_then(std::rc::Weak::upgrade) {
                trim_graphics_device(&decoder.object);
            }
        }
    });

    for (name, format, space) in presentation::FORMATS {
        if window.exiting() {
            break;
        }
        report.case(
            "swap_chain",
            json!({
                "format": name, "width_px": native_size.0, "height_px": native_size.1,
                "buffers": 2, "swap_effect": "FLIP_SEQUENTIAL"
            }),
            |values| {
                checkpoint(window)?;
                presentation::draw(
                    &gfx,
                    &device,
                    window,
                    (name, format, space),
                    native_size,
                    HOLD,
                    values,
                )
            },
        );
    }

    if !window.exiting() {
        report.case(
            "swap_chain_4k",
            json!({"format": "B8G8R8A8_UNORM", "width_px": 3840, "height_px": 2160}),
            |values| {
                checkpoint(window)?;
                presentation::draw(
                    &gfx,
                    &device,
                    window,
                    presentation::FORMATS[0],
                    SIZES[1],
                    HOLD,
                    values,
                )
            },
        );
    }

    if let (Ok(hdmi), Some(mode)) = (&hdmi, hdr_mode) {
        report.case(
            "display_hdr10_switch",
            json!({"eotf": "SMPTE ST 2084"}),
            |values| {
                let result = (|| {
                    checkpoint(window)?;
                    hdmi.request(window, &mode)?;
                    values["request_accepted"] = json!(true);
                    presentation::draw(
                        &gfx,
                        &device,
                        window,
                        presentation::FORMATS[1],
                        native_size,
                        HOLD,
                        values,
                    )
                })();
                let restored = hdmi.restore(RESTORE);
                values["restore_default"] = nested(
                    restored
                        .as_ref()
                        .map(|()| json!("ok"))
                        .map_err(|error| Failure {
                            detail: error.detail.clone(),
                            ..*error
                        }),
                );
                result.and(restored)
            },
        );
    } else if let Ok(hdmi) = &hdmi {
        restore(hdmi);
    }

    gfx.finish_group();
    let after_swap_chains = Memory::sample(Some(&device.adapter));
    after_swap_chains.report("after_swap_chains", &after_programs, &start, report);

    'external: for (width, height) in SIZES {
        for (name, format) in external::FORMATS {
            for route in Route::ALL {
                if window.exiting() {
                    break 'external;
                }
                report.case("external_texture", json!({
                    "route": route.name(), "format": name,
                    "source_width_px": width, "source_height_px": height,
                    "output_width_px": 1920, "output_height_px": 1080, "frames": external::FRAMES
                }), |values| {
                    checkpoint(window)?;
                    external::measure(&gfx, &device, decoder.as_deref().ok(), window,
                        Case { format, size: (width, height), route }, values)
                });
            }
        }
    }

    gfx.finish_group();
    let after_external = Memory::sample(Some(&device.adapter));
    after_external.report(
        "after_external_textures",
        &after_swap_chains,
        &start,
        report,
    );
    if let Ok(decoder) = &decoder {
        if let Ok(context) = d3d::Context::new(&decoder.object) {
            context.clear_and_flush();
        }
        trim_graphics_device(&decoder.object);
    }
    drop(decoder);

    'upload: for (width, height) in SIZES {
        if window.exiting() {
            break;
        }
        let pixels = Pixels::new(width as i32, height as i32);
        for sub in [false, true] {
            for pbo in [false, true] {
                if window.exiting() {
                    break 'upload;
                }
                report.case("texture_upload", json!({
                    "width_px": width, "height_px": height, "format": "RGBA8",
                    "operation": if sub { "glTexSubImage2D" } else { "glTexImage2D" },
                    "source": if pbo { "preloaded_pixel_unpack_buffer" } else { "client_memory" },
                    "iterations": upload::ITERATIONS
                }), |values| {
                    checkpoint(window)?;
                    let pixels = pixels.as_ref().map_err(|error| Failure { detail: error.detail.clone(), ..*error })?;
                    upload::measure(&gfx, window, pixels, sub, pbo, values)
                });
            }
        }
    }
    gfx.finish_group();
    let after_uploads = Memory::sample(Some(&device.adapter));
    after_uploads.report("after_uploads", &after_external, &start, report);
    after_uploads.report(
        "after_all_tests_programs_still_live",
        &after_programs,
        &start,
        report,
    );

    // Delete the linked-program sample, destroy the context and its base
    // pbuffer, then terminate the display and release EGL thread state.
    drop(programs);
    drop(gfx);
    drop(display);
    d3d::Context::new(&device.object)?.clear_and_flush();
    trim_graphics_device(&device.object);
    let after_cleanup = Memory::sample(Some(&device.adapter));
    after_cleanup.report("after_cleanup_and_trim", &after_uploads, &start, report);

    let mut counts = serde_json::Map::new();
    for status in ["ok", "failed", "unsupported", "interrupted"] {
        counts.insert(
            status.into(),
            json!(report
                .records
                .iter()
                .filter(|value| value["status"] == status)
                .count()),
        );
    }
    log_info(&format!("SUMMARY {}", Value::Object(counts.clone())));
    report.add("summary", json!({}), Value::Object(counts), Ok(()));
    if !window.exiting() {
        let mut values = json!({});
        // Recreate only what the summary needs, after the cleanup sample.
        let summary = Display::new(&device.object).and_then(|display| {
            let gfx = Graphics::new(&display)?;
            presentation::pattern(&gfx, &device, window, "final summary", &mut values)
        });
        let _chain = match summary {
            Ok(chain) => {
                report.add("summary_presentation", json!({}), values, Ok(()));
                Some(chain)
            }
            Err(error) => {
                report.add("summary_presentation", json!({}), values, Err(error));
                None
            }
        };
        while !window.exiting() {
            window
                .checkpoint()
                .map_err(|error| d3d::hr("CoreDispatcher.ProcessEvents", error))?;
            thread::sleep(Duration::from_millis(20));
        }
    }
    Ok(())
}
