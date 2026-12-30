//! The two ProGPU backends of the framework, drawing the picture offscreen on devices of their own.
//! Their window presentation is not part of the probe: ControlCatalog.Xbox shows it.

use crate::pixels::{Picture, Pixels, Rgba, TEXT};
use crate::results::{Failure, Result};
use crate::skia_picture::INTER;
use crate::stage::Stage;
use ferroui_base::media::immutable::{
    ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutableSolidColorBrush,
};
use ferroui_base::media::text_formatting::TextShaperOptions;
use ferroui_base::media::{
    BoxShadows, Color, FontSimulations, GlyphTypeface, GradientSpreadMethod,
};
use ferroui_base::platform::{IDrawingContextImpl, IFontManagerImpl, ITextShaperImpl};
use ferroui_base::utilities::ReadOnlyMemory;
use ferroui_base::{FerroLocator, Point, Rect, RelativePoint, RelativeUnit, RoundedRect, Vector};
use serde_json::{json, Value};
use std::rc::Rc;
use std::time::Instant;

const PICTURE: (u32, u32) = (1280, 720);

fn colour([red, green, blue, _]: Rgba) -> Color {
    Color::from_rgb(red, green, blue)
}

fn gradient(picture: &Picture) -> ImmutableLinearGradientBrush {
    let at = |x| Some(RelativePoint::new(x, 0.0, RelativeUnit::Relative));
    let stops = [
        ImmutableGradientStop::new(0.0, colour(picture.left)),
        ImmutableGradientStop::new(1.0, colour(picture.right)),
    ];
    ImmutableLinearGradientBrush::new(
        &stops,
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        at(0.0),
        at(1.0),
        None,
    )
}

fn rounded_rectangle(picture: &Picture) -> RoundedRect {
    let [left, top, right, bottom] = picture.rectangle().map(f64::from);
    let rectangle = Rect::new(left, top, right - left, bottom - top);
    RoundedRect::from_uniform_radii(
        rectangle,
        Vector::new(f64::from(picture.radius()), f64::from(picture.radius())),
    )
}

/// The time since `start` in `values`, under the name of the step that ended.
fn lap(values: &mut Value, name: &str, start: Instant) {
    values["elapsed_ms"][name] = json!(start.elapsed().as_secs_f64() * 1000.0);
}

/// Draws the picture with one of the crates, which have the same types. The two closures are where
/// the device differs: rendering a scene to a target of a size, and reading the target.
macro_rules! draw_picture {
    ($library:ident, $stage:expr, $values:expr, $render_and_read:expr) => {{
        use $library::{
            ProGpuDevice, ProGpuDrawingContext, ProGpuEngine, ProGpuFontManager, ProGpuGlyphRun,
            ProGpuTextShaper, SceneBuilder, TargetFormat,
        };
        let (stage, values): (&Stage, &mut Value) = ($stage, $values);
        let picture = Picture::gradient(PICTURE.0, PICTURE.1, false);
        let start = Instant::now();
        stage.step("ProGpuDevice::new");
        let device = ProGpuDevice::new()
            .map_err(|error| Failure::new(format!("ProGpuDevice::new: {error}")))?;
        lap(values, "device", start);
        stage.step("ProGpuEngine::new");
        let engine = ProGpuEngine::new(&Rc::new(device), TargetFormat::Rgba8)
            .map_err(|error| Failure::new(format!("ProGpuEngine::new: {error}")))?;
        lap(values, "engine", start);

        stage.step("ProGPU text shaping");
        let scope = FerroLocator::enter_scope();
        let shaper: Rc<dyn ITextShaperImpl> = Rc::new(ProGpuTextShaper::new());
        FerroLocator::current_mutable()
            .bind::<dyn ITextShaperImpl>()
            .to_constant(shaper.clone());
        let typeface = ProGpuFontManager::new()
            .try_create_glyph_typeface_from_stream(&mut &INTER[..], FontSimulations::None)
            .and_then(|typeface| GlyphTypeface::new(typeface, FontSimulations::None).ok())
            .ok_or_else(|| Failure::new("ProGPU did not read the font"))?;
        let size = f64::from(picture.text_size());
        let options = TextShaperOptions::with_all(typeface.clone(), size, 0, None, 0.0, 0.0, None);
        let units = ReadOnlyMemory::from_vec(TEXT.encode_utf16().collect());
        let glyphs = shaper.shape_text(&units, &options).glyph_infos().to_vec();
        let (x, y) = picture.text_origin();
        let run = ProGpuGlyphRun::new(
            &typeface,
            size,
            &glyphs,
            Point::new(f64::from(x), f64::from(y)),
        );
        typeface.dispose();
        scope.dispose();

        let white = ImmutableSolidColorBrush::new(Color::from_rgb(255, 255, 255));
        for frame in ["first_frame", "second_frame"] {
            stage.step("ProGPU scene recording");
            let begin = Instant::now();
            let mut context = ProGpuDrawingContext::new(SceneBuilder::new(), None);
            context.clear(Color::from_rgb(0, 0, 0));
            let all = RoundedRect::from(Rect::new(
                0.0,
                0.0,
                f64::from(PICTURE.0),
                f64::from(PICTURE.1),
            ));
            context.draw_rectangle(Some(&gradient(&picture)), None, all, &BoxShadows::default());
            context.draw_rectangle(
                Some(&white),
                None,
                rounded_rectangle(&picture),
                &BoxShadows::default(),
            );
            context.draw_glyph_run(Some(&white), &run);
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
            #[allow(clippy::redundant_closure_call)]
            let bytes: Vec<u8> = ($render_and_read)(&engine, &scene)
                .map_err(|error| Failure::new(format!("ProGpuEngine::render_scene: {error}")))?;
            lap(values, frame, begin);
            if frame == "first_frame" {
                lap(values, "start_to_first_frame", start);
            }
            picture.check(
                &Pixels::from_rows(&bytes, PICTURE.0 as usize * 4, PICTURE, false),
                values,
            )?;
            stage.pump()?;
        }
        Ok(())
    }};
}

/// The shaders this console compiled itself and kept for the next start: those that are not in the
/// table the Rust backend is built with.
fn shaders_compiled_here() -> Option<usize> {
    let folder = ferroui_uwp::local_cache()?
        .join("ferroui")
        .join("dxbc-cache");
    Some(std::fs::read_dir(folder).map_or(0, |files| {
        files
            .flatten()
            .filter(|file| file.path().extension().is_some_and(|kind| kind == "dxbc"))
            .count()
    }))
}

/// ProGPU in Rust over wgpu 31.
pub fn run_rust(stage: &Stage, values: &mut Value) -> Result {
    values["shaders_compiled_here"]["before"] = json!(shaders_compiled_here());
    let result = draw_rust(stage, values);
    values["shaders_compiled_here"]["after"] = json!(shaders_compiled_here());
    result
}

fn draw_rust(stage: &Stage, values: &mut Value) -> Result {
    draw_picture!(
        ferroui_progpu_rust,
        stage,
        values,
        |engine: &ProGpuEngine, scene: &SceneBuilder| {
            let device = engine.device();
            let (texture, view) = device.create_target(PICTURE.0, PICTURE.1);
            let (id, generation) = (scene.scene_id(), scene.generation());
            engine
                .render_scene(
                    id,
                    generation,
                    &view,
                    Some(&texture),
                    PICTURE.0,
                    PICTURE.1,
                    false,
                )
                .map(|_| device.read_rgba8(&texture, PICTURE.0, PICTURE.1))
        }
    )
}

/// ProGPU in C++ over wgpu-native.
pub fn run_native(stage: &Stage, values: &mut Value) -> Result {
    draw_picture!(
        ferroui_progpu,
        stage,
        values,
        |engine: &ProGpuEngine, scene: &SceneBuilder| {
            let device = engine.device();
            let (texture, view) = device.create_target(PICTURE.0, PICTURE.1);
            let (id, generation) = (scene.scene_id(), scene.generation());
            let pixels = engine
                .render_scene(id, generation, view, PICTURE.0, PICTURE.1, false)
                .map(|_| device.read_rgba8(texture, PICTURE.0, PICTURE.1));
            // SAFETY: the target made above on this device, which is not used again.
            unsafe { device.release_texture(texture, view) };
            pixels
        }
    )
}
