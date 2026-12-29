//! Draws the picture of the drawing cases with Skia.

use crate::pixels::{Picture, Rgba, TEXT};
use crate::results::{Failure, Result};
use skia_safe::gradient::{shaders, Colors, Gradient, Interpolation};
use skia_safe::{
    BlurStyle, Canvas, Color, Color4f, Data, Font, FontMgr, MaskFilter, Paint, Point, RRect, Rect,
    TileMode, Typeface,
};

/// The bytes of the font of the text, which does not depend on the fonts of the console.
pub const INTER: &[u8] = include_bytes!("../../src/FerroUI.Fonts.Inter/Assets/Inter-Regular.ttf");

pub fn typeface() -> Result<Typeface> {
    FontMgr::new()
        .new_from_data(Data::new_copy(INTER), None)
        .ok_or_else(|| Failure::new("Skia did not read the font"))
}

pub fn draw(canvas: &Canvas, picture: &Picture, typeface: &Typeface) -> Result {
    let colour = |[r, g, b, a]: Rgba| Color::from_argb(a, r, g, b);
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    let colours = [picture.left, picture.right].map(|end| Color4f::from(colour(end)));
    let gradient = Gradient::new(
        Colors::new(&colours, None, TileMode::Clamp, None),
        Interpolation::default(),
    );
    let ends = (Point::new(0.0, 0.0), Point::new(picture.width as f32, 0.0));
    let shader = shaders::linear_gradient(ends, &gradient, None);
    paint.set_shader(shader.ok_or_else(|| Failure::new("Skia made no gradient"))?);
    canvas.draw_paint(&paint);
    paint.set_shader(None);

    let [left, top, right, bottom] = picture.rectangle();
    let rectangle = RRect::new_rect_xy(
        Rect::new(left, top, right, bottom),
        picture.radius(),
        picture.radius(),
    );
    if picture.shadow {
        let blur = MaskFilter::blur(BlurStyle::Normal, picture.shadow_blur(), None);
        paint.set_mask_filter(blur.ok_or_else(|| Failure::new("Skia made no blur"))?);
        paint.set_color(Color::BLACK);
        canvas.draw_rrect(rectangle, &paint);
        paint.set_mask_filter(None);
    }
    paint.set_color(Color::WHITE);
    canvas.draw_rrect(rectangle, &paint);
    canvas.draw_str(
        TEXT,
        picture.text_origin(),
        &Font::new(typeface.clone(), picture.text_size()),
        &paint,
    );
    Ok(())
}
