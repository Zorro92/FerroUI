//! Runs the cases one after the other and shows how far they are.

use crate::composition::{self, Scene};
use crate::journal::Journal;
use crate::results::{Failure, Result};
use crate::stage::{Stage, Window, FRAMES};
use crate::status_screen::{StatusScreen, ALL_ENDED, A_CASE_CRASHED};
use crate::{
    angle, d3d11, d3d12, direct2d, log_capture, progpu, progpu_shapes, shader_compiler, system,
    watchdog, wgpu_dx12,
};
use ferroui_microcom::HResult;
use ferroui_uwp::{app_memory_usage, local_state, log_info, trim_graphics_device, RawWindow};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const RESULT_FILE: &str = "renderer-probe-results.json";
/// The status of a case the user left; it runs again at the next start.
const LEFT: &str = "interrupted";

type Run = Box<dyn Fn(&Stage, &mut Value) -> Result>;

pub struct Case {
    pub name: &'static str,
    pub parameters: Value,
    pub run: Run,
}

fn case(
    name: &'static str,
    parameters: Value,
    run: impl Fn(&Stage, &mut Value) -> Result + 'static,
) -> Case {
    Case {
        name,
        parameters,
        run: Box::new(run),
    }
}

/// The cases in their order. Those that put a visual on the view are last, because the system may
/// not give the window a swap chain of its own after that.
pub fn cases() -> Vec<Case> {
    let frames = || json!({"frames": FRAMES});
    let mut cases = vec![case("system", json!({}), system::describe)];
    for (level, _) in d3d11::LEVELS {
        cases.push(case(
            "d3d11_levels",
            json!({"feature_level": level}),
            move |stage, values| d3d11::check_level(level, stage, values),
        ));
    }
    for (name, level) in d3d12::LEVELS {
        cases.push(case(
            "d3d12_device",
            json!({"feature_level": name}),
            move |stage, values| d3d12::check_level(level, stage, values),
        ));
    }
    cases.push(case("shader_compiler", json!({}), shader_compiler::check));
    cases.push(case("swapchain_d3d11", frames(), d3d11::present_to_window));
    cases.push(case("swapchain_d3d12", frames(), d3d12::present_to_window));
    for level in ["11_0", "10_1"] {
        cases.push(case(
            "direct2d",
            json!({"feature_level": level}),
            move |stage, values| direct2d::run(level, stage, values),
        ));
    }
    for level in ["11_0", "10_1", "10_0", "9_3"] {
        cases.push(case(
            "angle",
            json!({"feature_level": level}),
            move |stage, values| angle::run(level, stage, values),
        ));
    }
    cases.push(case(
        "wgpu_dx12",
        json!({"target": "offscreen"}),
        wgpu_dx12::run_offscreen,
    ));
    cases.push(case(
        "progpu_rust",
        json!({"target": "offscreen"}),
        progpu::run_rust,
    ));
    cases.push(case(
        "progpu_native",
        json!({"target": "offscreen"}),
        progpu::run_native,
    ));
    for &shape in progpu_shapes::SHAPES {
        cases.push(case(
            "progpu_shape",
            json!({"engine": "rust", "shape": shape}),
            move |stage, values| progpu_shapes::run_rust(shape, stage, values),
        ));
        cases.push(case(
            "progpu_shape",
            json!({"engine": "native", "shape": shape}),
            move |stage, values| progpu_shapes::run_native(shape, stage, values),
        ));
    }
    cases.push(case(
        "direct_composition",
        json!({}),
        composition::check_direct_composition,
    ));
    cases.push(case(
        "composition_d3d11",
        frames(),
        composition::present_d3d11,
    ));
    cases.push(case(
        "composition_d3d12",
        frames(),
        composition::present_d3d12,
    ));
    cases.push(case(
        "wgpu_dx12",
        json!({"target": "composition"}),
        wgpu_dx12::present_to_window,
    ));
    cases
}

/// Dispatches the events of the window. Fails when the user leaves the application; a suspension
/// or the Back button does not end the case.
fn pump(window: &RawWindow, journal: &RefCell<Journal>) -> Result {
    let went_on = watchdog::paused(|| window.checkpoint())
        .map_err(|error| Failure::hresult("CoreDispatcher.ProcessEvents", error.0))?;
    if window.exiting() {
        return Err(Failure {
            status: LEFT,
            ..Failure::new("The user left the application")
        });
    }
    if !went_on {
        journal.borrow_mut().set_interrupted(false);
    }
    Ok(())
}

pub fn run(window: RawWindow) -> std::result::Result<(), HResult> {
    log_capture::install();
    let path = local_state().map(|folder| folder.join(RESULT_FILE));
    if path.is_none() {
        log_info(
            "The local folder of the package is not available: the results are only in this log",
        );
    }
    let journal = Rc::new(RefCell::new(Journal::open(path, &build_identity())));
    let screen = StatusScreen::new()
        .inspect_err(|error| log_failure("The status screen", error))
        .ok();
    install_cleanup(&window, &journal, screen.as_ref());
    watchdog::start();

    let (width, height) = window.pixel_size();
    let pump = || pump(&window, &journal);
    let step = |call: &str| {
        watchdog::progress();
        journal.borrow_mut().step(call);
    };
    let stage = Stage {
        window: Window::Core(window.window()?),
        size: (width.max(1) as u32, height.max(1) as u32),
        pump: &pump,
        step: &step,
    };
    if run_cases(&stage, &journal, screen.as_ref()) {
        journal.borrow_mut().finish_run();
        let crashed = journal.borrow().any_crashed();
        log_info(&format!(
            "The run is complete: {}",
            journal.borrow().counts()
        ));
        hold_final_colour(
            &stage,
            screen.as_ref(),
            if crashed { A_CASE_CRASHED } else { ALL_ENDED },
        );
    }
    log_info("The renderer probe exits");
    Ok(())
}

/// A build is told from another by its version and file, so that the results of an older one are
/// not continued.
fn build_identity() -> String {
    let file = std::env::current_exe().and_then(std::fs::metadata);
    let written = file.as_ref().ok().and_then(|file| file.modified().ok());
    let seconds = written
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |age| age.as_secs());
    format!(
        "{} {} {seconds}",
        env!("CARGO_PKG_VERSION"),
        file.map_or(0, |file| file.len())
    )
}

/// The system may end a suspended application, which is not a crash of the running case.
fn install_cleanup(
    window: &RawWindow,
    journal: &Rc<RefCell<Journal>>,
    screen: Option<&StatusScreen>,
) {
    let journal = journal.clone();
    let device = screen.map(|screen| screen.device().clone());
    window.set_cleanup(move |suspending| {
        if !suspending {
            return;
        }
        if let Ok(mut journal) = journal.try_borrow_mut() {
            journal.set_interrupted(true);
        }
        if let Some(device) = &device {
            trim_graphics_device(device);
        }
    });
}

/// Runs the cases that have no record yet. Returns false when the user left.
fn run_cases(stage: &Stage, journal: &RefCell<Journal>, screen: Option<&StatusScreen>) -> bool {
    let cases = cases();
    for case in &cases {
        if journal
            .borrow()
            .status(case.name, &case.parameters)
            .is_some()
        {
            continue;
        }
        show_progress(stage, journal, screen, &cases);
        if !run_case(stage, journal, case) {
            return false;
        }
    }
    (stage.pump)().is_ok()
}

fn run_case(stage: &Stage, journal: &RefCell<Journal>, case: &Case) -> bool {
    log_info(&format!("{} {} starts", case.name, case.parameters));
    let _ = log_capture::take();
    let before = app_memory_usage();
    journal.borrow_mut().start(case.name, &case.parameters);
    watchdog::progress();
    let mut values = json!({});
    let start = Instant::now();
    let result = (case.run)(stage, &mut values);
    values["duration_ms"] = json!(start.elapsed().as_secs_f64() * 1000.0);
    values["app_memory_bytes"] = json!({"before": before, "after": app_memory_usage()});
    if let Some(messages) = log_capture::take() {
        values["log"] = messages;
    }
    let left = result.as_ref().is_err_and(|error| error.status == LEFT);
    let mut journal = journal.borrow_mut();
    if left {
        journal.set_interrupted(true);
    } else {
        journal.finish(values, &result);
        match &result {
            Ok(()) => log_info(&format!("{} {} ok", case.name, case.parameters)),
            Err(error) => log_failure(&format!("{} {}", case.name, case.parameters), error),
        }
    }
    if let Some(error) = journal.take_write_error() {
        log_info(&format!("{RESULT_FILE} was not written: {error}"));
    }
    !left
}

fn log_failure(what: &str, error: &Failure) {
    log_info(&format!("{what} {}", error.to_json()));
}

fn show_progress(
    stage: &Stage,
    journal: &RefCell<Journal>,
    screen: Option<&StatusScreen>,
    cases: &[Case],
) {
    let Some(screen) = screen else { return };
    let statuses: Vec<Option<String>> = {
        let journal = journal.borrow();
        cases
            .iter()
            .map(|case| {
                journal
                    .status(case.name, &case.parameters)
                    .map(str::to_owned)
            })
            .collect()
    };
    if let Err(error) = screen.show_progress(stage, &statuses) {
        log_failure("The status screen", &error);
    }
}

/// Keeps one colour on the screen until the user leaves: with a chain of the window, and above it
/// with a visual, for the case that the window shows nothing after the compositor had the view.
fn hold_final_colour(stage: &Stage, screen: Option<&StatusScreen>, colour: [u8; 4]) {
    let chain = screen.and_then(|screen| {
        screen
            .show_colour(stage, colour)
            .inspect_err(|error| log_failure("The final colour in the window", error))
            .ok()
    });
    let scene = Scene::new(stage)
        .and_then(|scene| scene.show_colour(colour).map(|()| scene))
        .inspect_err(|error| log_failure("The final colour in the compositor", error))
        .ok();
    while stage.pump().is_ok() {
        std::thread::sleep(Duration::from_millis(20));
    }
    drop((scene, chain));
}
