//! Single drawings with the two ProGPU backends, each on a device of its own: which kinds of shape
//! reach the target, and what the first one of a kind costs.

use crate::progpu::{counting_native, counting_rust, render_native, render_rust};
use crate::results::{Failure, Result};
use crate::stage::Stage;
use ferroui_base::media::immutable::{
    ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutablePen,
    ImmutableRadialGradientBrush, ImmutableSolidColorBrush,
};
use ferroui_base::media::{
    BoxShadow, BoxShadows, Color, GradientSpreadMethod, IBrush, PenLineCap, PenLineJoin,
};
use ferroui_base::platform::{IDrawingContextImpl, IGeometryContext, IGeometryImpl};
use ferroui_base::{Matrix, Point, Rect, RelativePoint, RelativeUnit, RoundedRect, Vector};
use serde_json::{json, Value};
use std::rc::Rc;
use std::time::Instant;

const SIZE: (u32, u32) = (320, 180);
const AREA: Rect = Rect::new(40.0, 30.0, 240.0, 120.0);

pub const SHAPES: &[&str] = &[
    "solid_rectangle",
    "solid_rounded",
    "solid_ellipse",
    "solid_rotated",
    "border_rectangle",
    "border_ellipse",
    "line",
    "path_fill",
    "path_stroke",
    "shadow",
    "linear_rectangle",
    "linear_rounded",
    "linear_ellipse",
    "radial_rectangle",
    "path_gradient",
    "clip_rounded",
    "clip_path",
    "clip_gradient",
    "opacity_layer",
];

fn orange() -> ImmutableSolidColorBrush {
    ImmutableSolidColorBrush::new(Color::from_rgb(230, 160, 40))
}

fn red_to_blue() -> [ImmutableGradientStop; 2] {
    [
        ImmutableGradientStop::new(0.0, Color::from_rgb(200, 40, 40)),
        ImmutableGradientStop::new(1.0, Color::from_rgb(40, 40, 200)),
    ]
}

fn relative(x: f64, y: f64) -> Option<RelativePoint> {
    Some(RelativePoint::new(x, y, RelativeUnit::Relative))
}

fn linear() -> ImmutableLinearGradientBrush {
    let (from, to) = (relative(0.0, 0.0), relative(1.0, 0.0));
    let pad = GradientSpreadMethod::Pad;
    ImmutableLinearGradientBrush::new(&red_to_blue(), 1.0, None, None, pad, from, to, None)
}

fn radial() -> ImmutableRadialGradientBrush {
    let (centre, origin) = (relative(0.5, 0.5), relative(0.5, 0.5));
    let pad = GradientSpreadMethod::Pad;
    ImmutableRadialGradientBrush::new(
        &red_to_blue(),
        1.0,
        None,
        None,
        pad,
        centre,
        origin,
        None,
        None,
        None,
    )
}

fn pen() -> ImmutablePen {
    let (cap, join) = (PenLineCap::Round, PenLineJoin::Round);
    ImmutablePen::new(Some(Rc::new(orange())), 6.0, None, cap, join, 10.0)
}

fn shadow() -> BoxShadows {
    BoxShadows::new(BoxShadow {
        offset_x: 0.0,
        offset_y: 6.0,
        blur: 16.0,
        spread: 0.0,
        color: Color::from_rgb(90, 200, 90),
        is_inset: false,
    })
}

fn add_triangle(path: &mut dyn IGeometryContext) {
    path.begin_figure(Point::new(50.0, 150.0), true);
    path.line_to(Point::new(160.0, 30.0), true);
    path.line_to(Point::new(270.0, 140.0), true);
    path.end_figure(true);
}

/// Draws one of `SHAPES`. `triangle` is the path of [`add_triangle`] as a geometry of the backend.
fn draw(shape: &str, context: &mut dyn IDrawingContextImpl, triangle: &dyn IGeometryImpl) {
    let (solid, linear, pen) = (orange(), linear(), pen());
    let plain = RoundedRect::from(AREA);
    let round = RoundedRect::from_uniform_radii(AREA, Vector::new(20.0, 20.0));
    let none = BoxShadows::default();
    match shape {
        "solid_rectangle" => context.draw_rectangle(Some(&solid), None, plain, &none),
        "solid_rounded" => context.draw_rectangle(Some(&solid), None, round, &none),
        "solid_ellipse" => context.draw_ellipse(Some(&solid), None, AREA),
        "solid_rotated" => {
            context.set_transform(Matrix::create_rotation(0.2));
            context.draw_rectangle(Some(&solid), None, plain, &none);
        }
        "border_rectangle" => context.draw_rectangle(None, Some(&pen), round, &none),
        "border_ellipse" => context.draw_ellipse(None, Some(&pen), AREA),
        "line" => context.draw_line(Some(&pen), Point::new(40.0, 40.0), Point::new(280.0, 130.0)),
        "path_fill" => context.draw_geometry(Some(&solid), None, triangle),
        "path_stroke" => context.draw_geometry(None, Some(&pen), triangle),
        "shadow" => context.draw_rectangle(Some(&solid), None, round, &shadow()),
        "linear_rectangle" => context.draw_rectangle(Some(&linear), None, plain, &none),
        "linear_rounded" => context.draw_rectangle(Some(&linear), None, round, &none),
        "linear_ellipse" => context.draw_ellipse(Some(&linear), None, AREA),
        "radial_rectangle" => context.draw_rectangle(Some(&radial()), None, plain, &none),
        "path_gradient" => context.draw_geometry(Some(&linear), None, triangle),
        "clip_rounded" | "clip_gradient" => {
            let brush: &dyn IBrush = if shape == "clip_rounded" {
                &solid
            } else {
                &linear
            };
            let all = Rect::new(0.0, 0.0, f64::from(SIZE.0), f64::from(SIZE.1));
            context.push_clip_rounded(round);
            context.draw_rectangle(Some(brush), None, RoundedRect::from(all), &none);
            context.pop_clip();
        }
        "clip_path" => {
            context.push_clip_rounded(round);
            context.draw_geometry(Some(&solid), None, triangle);
            context.pop_clip();
        }
        "opacity_layer" => {
            context.push_opacity(0.5, None);
            context.draw_rectangle(Some(&solid), None, plain, &none);
            context.pop_opacity();
        }
        _ => unreachable!("{shape}"),
    }
}

/// How much of the target the shape covers and the sums of its channels, which tell two drawings
/// apart without the pixels. A target without any shape fails.
fn measure(pixels: &[u8], values: &mut Value) -> Result {
    let mut lit = 0u64;
    let mut sums = [0u64; 3];
    for pixel in pixels.as_chunks::<4>().0 {
        lit += u64::from(pixel[..3].iter().any(|&channel| channel > 8));
        for (sum, &channel) in sums.iter_mut().zip(pixel) {
            *sum += u64::from(channel);
        }
    }
    values["lit_pixels"] = json!(lit);
    values["sum_rgb"] = json!(sums);
    if lit == 0 {
        return Err(Failure::new("The target is empty"));
    }
    Ok(())
}

/// Draws the shape twice with one of the crates, which have the same types, on a new device.
macro_rules! draw_twice {
    ($library:ident, $render:path, $shape:expr, $stage:expr, $values:expr) => {{
        use $library::{
            PathBuilder, ProGpuDevice, ProGpuDrawingContext, ProGpuEngine, ProGpuGeometry,
            SceneBuilder, TargetFormat,
        };
        let (stage, values): (&Stage, &mut Value) = ($stage, $values);
        let start = Instant::now();
        stage.step("ProGpuDevice::new");
        let device = ProGpuDevice::new()
            .map_err(|error| Failure::new(format!("ProGpuDevice::new: {error}")))?;
        stage.step("ProGpuEngine::new");
        let engine = ProGpuEngine::new(&Rc::new(device), TargetFormat::Rgba8)
            .map_err(|error| Failure::new(format!("ProGpuEngine::new: {error}")))?;
        values["elapsed_ms"]["device"] = json!(start.elapsed().as_secs_f64() * 1000.0);
        let mut path = PathBuilder::default();
        add_triangle(&mut path);
        let triangle = ProGpuGeometry::new(path.finish());
        for frame in ["first_frame", "second_frame"] {
            let begin = Instant::now();
            let mut context = ProGpuDrawingContext::new(SceneBuilder::new(), None);
            context.clear(Color::from_rgb(0, 0, 0));
            draw($shape, &mut context, triangle.as_ref());
            let (mut scene, error) = context.finish();
            if let Some(error) = error {
                return Err(Failure::new(format!(
                    "ProGpuDrawingContext::finish: {error:?}"
                )));
            }
            let stream = scene
                .build()
                .map_err(|error| Failure::new(format!("SceneBuilder::build: {error:?}")))?
                .to_vec();
            stage.step("ProGpuEngine::update_scene");
            engine
                .update_scene(&stream)
                .map_err(|error| Failure::new(format!("ProGpuEngine::update_scene: {error}")))?;
            stage.step("ProGpuEngine::render_scene");
            let pixels = $render(&engine, &scene, SIZE)
                .map_err(|error| Failure::new(format!("ProGpuEngine::render_scene: {error}")))?;
            values["elapsed_ms"][frame] = json!(begin.elapsed().as_secs_f64() * 1000.0);
            measure(&pixels, values)?;
            stage.pump()?;
        }
        Ok(())
    }};
}

/// Draws `shape`, one of `SHAPES`, with ProGPU in Rust.
pub fn run_rust(shape: &str, stage: &Stage, values: &mut Value) -> Result {
    counting_rust(values, |values| {
        draw_twice!(ferroui_progpu_rust, render_rust, shape, stage, values)
    })
}

/// Draws `shape`, one of `SHAPES`, with ProGPU in C++.
pub fn run_native(shape: &str, stage: &Stage, values: &mut Value) -> Result {
    counting_native(values, |values| {
        draw_twice!(ferroui_progpu, render_native, shape, stage, values)
    })
}
