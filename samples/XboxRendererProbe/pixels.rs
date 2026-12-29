//! Pixels read back from the graphics processor, and the picture the drawing cases are checked with.

use crate::results::{Failure, Result};
use serde_json::{json, Value};

pub type Rgba = [u8; 4];

/// The rows of an image from the top, as eight-bit red, green, blue and alpha.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<Rgba>,
}

impl Pixels {
    /// Copies rows of `pitch` bytes. `bgra` tells that blue is the first byte.
    pub fn from_rows(bytes: &[u8], pitch: usize, (width, height): (u32, u32), bgra: bool) -> Self {
        let rgba = bytes
            .chunks(pitch)
            .take(height as usize)
            .flat_map(|row| row[..width as usize * 4].as_chunks::<4>().0)
            .map(|p| {
                if bgra {
                    [p[2], p[1], p[0], p[3]]
                } else {
                    [p[0], p[1], p[2], p[3]]
                }
            })
            .collect();
        Self {
            width,
            height,
            rgba,
        }
    }

    pub fn at(&self, x: u32, y: u32) -> Rgba {
        self.rgba[(y * self.width + x) as usize]
    }

    fn flipped(&self) -> Self {
        Self {
            width: self.width,
            height: self.height,
            rgba: self
                .rgba
                .chunks(self.width as usize)
                .rev()
                .flatten()
                .copied()
                .collect(),
        }
    }
}

/// The largest difference of the colour channels.
pub fn difference(a: Rgba, b: Rgba) -> u8 {
    (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0)
}

/// Compares one read-back pixel with the solid colour a frame was cleared to.
pub fn check_solid(actual: Rgba, expected: Rgba, values: &mut Value) -> Result {
    values["readback"] = json!({"expected_rgba": expected, "actual_rgba": actual});
    if difference(actual, expected) <= 2 {
        Ok(())
    } else {
        Err(Failure::new(
            "The read-back pixel is not the colour of the clear",
        ))
    }
}

pub const TEXT: &str = "FerroUI 0123";
pub const WHITE: Rgba = [255, 255, 255, 255];

/// A picture of a background, a white rounded rectangle in the upper half and a line of white text
/// below the middle, at places relative to its size.
#[derive(Clone, Copy)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// The colours at the left and right edge, with a linear gradient between them.
    pub left: Rgba,
    pub right: Rgba,
    /// Whether the rounded rectangle has a blurred black shadow below it.
    pub shadow: bool,
}

impl Picture {
    pub fn gradient(width: u32, height: u32, shadow: bool) -> Self {
        Self {
            width,
            height,
            left: [200, 40, 40, 255],
            right: [40, 40, 200, 255],
            shadow,
        }
    }

    fn scaled(&self, x: f32, y: f32) -> (f32, f32) {
        (self.width as f32 * x, self.height as f32 * y)
    }

    /// Left, top, right and bottom of the rounded rectangle.
    pub fn rectangle(&self) -> [f32; 4] {
        let (left, top) = self.scaled(0.25, 0.15);
        let (right, bottom) = self.scaled(0.75, 0.4);
        [left, top, right, bottom].map(f32::round)
    }

    pub fn radius(&self) -> f32 {
        (self.height as f32 * 0.06).round()
    }

    /// The standard deviation of the blur of the shadow.
    pub fn shadow_blur(&self) -> f32 {
        self.height as f32 * 0.02
    }

    /// The start of the baseline of the text.
    pub fn text_origin(&self) -> (f32, f32) {
        let (x, y) = self.scaled(0.1, 0.75);
        (x.round(), y.round())
    }

    pub fn text_size(&self) -> f32 {
        (self.height as f32 * 0.15).round()
    }

    fn background(&self, x: u32) -> Rgba {
        let t = (x as f32 + 0.5) / self.width as f32;
        std::array::from_fn(|i| {
            let (left, right) = (f32::from(self.left[i]), f32::from(self.right[i]));
            (left + (right - left) * t).round() as u8
        })
    }

    /// Finds the parts of the picture in `pixels`, whichever edge is the first row.
    pub fn check(&self, pixels: &Pixels, values: &mut Value) -> Result {
        if (pixels.width, pixels.height) != (self.width, self.height) {
            return Err(Failure::new(format!(
                "The read-back image is {}x{}",
                pixels.width, pixels.height
            )));
        }
        let upright = self.parts(pixels);
        if upright.passed() {
            values["readback"] = upright.to_json(false);
            return Ok(());
        }
        let flipped = self.parts(&pixels.flipped());
        if flipped.passed() {
            values["readback"] = flipped.to_json(true);
            return Ok(());
        }
        values["readback"] = upright.to_json(false);
        Err(Failure::new(format!(
            "The read-back image lacks: {}",
            upright.missing().join(", ")
        )))
    }

    fn parts(&self, pixels: &Pixels) -> Parts {
        let row = self.height * 55 / 100;
        let samples =
            [2, self.width / 2, self.width - 3].map(|x| (self.background(x), pixels.at(x, row)));
        let [left, top, right, bottom] = self.rectangle().map(|edge| edge as u32);
        let middle = (left + right) / 2;
        let below = bottom + (self.shadow_blur() / 2.0) as u32 + 1;
        Parts {
            background: samples,
            rectangle: pixels.at(middle, (top + bottom) / 2),
            corner: pixels.at(left + 1, top + 1),
            shadow: self
                .shadow
                .then(|| (self.background(middle), pixels.at(middle, below))),
            text_coverage: self.text_coverage(pixels),
        }
    }

    /// The part of the box around the text that is clearly lighter than the background.
    fn text_coverage(&self, pixels: &Pixels) -> f64 {
        let ((left, baseline), size) = (self.text_origin(), self.text_size());
        let columns = left as u32..((left + size * 6.0) as u32).min(self.width);
        let rows = (baseline - size * 0.75) as u32..baseline as u32;
        let all = columns.len() * rows.len();
        let covered = rows
            .flat_map(|y| columns.clone().map(move |x| (x, y)))
            .filter(|&(x, y)| pixels.at(x, y)[1] > self.background(x)[1].saturating_add(100))
            .count();
        covered as f64 / all as f64
    }
}

struct Parts {
    /// Expected and actual colours at the left edge, in the middle and at the right edge.
    background: [(Rgba, Rgba); 3],
    rectangle: Rgba,
    corner: Rgba,
    shadow: Option<(Rgba, Rgba)>,
    text_coverage: f64,
}

impl Parts {
    fn missing(&self) -> Vec<&'static str> {
        let sum = |colour: Rgba| colour[..3].iter().map(|&c| u32::from(c)).sum::<u32>();
        let background = self
            .background
            .iter()
            .all(|&(expected, actual)| difference(expected, actual) <= 6);
        let rectangle =
            difference(self.rectangle, WHITE) <= 3 && difference(self.corner, WHITE) > 20;
        let shadow = self
            .shadow
            .is_none_or(|(expected, actual)| sum(actual) + 30 < sum(expected));
        let text = (0.05..0.6).contains(&self.text_coverage);
        [
            (background, "background"),
            (rectangle, "rounded rectangle"),
            (shadow, "blurred shadow"),
            (text, "text"),
        ]
        .into_iter()
        .filter_map(|(found, name)| (!found).then_some(name))
        .collect()
    }

    fn passed(&self) -> bool {
        self.missing().is_empty()
    }

    fn to_json(&self, first_row_is_bottom: bool) -> Value {
        json!({
            "background": self.background.map(|(expected, actual)| json!({"expected_rgba": expected, "actual_rgba": actual})),
            "rectangle_rgba": self.rectangle,
            "rectangle_corner_rgba": self.corner,
            "shadow": self.shadow.map(|(without, actual)| json!({"without_shadow_rgba": without, "actual_rgba": actual})),
            "text_coverage": self.text_coverage,
            "first_row_is_bottom": first_row_is_bottom,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The picture as a drawing case makes it, with blocks for letters.
    fn draw(picture: &Picture, with_text: bool) -> Pixels {
        let [left, top, right, bottom] = picture.rectangle();
        let ((text_x, baseline), size) = (picture.text_origin(), picture.text_size());
        let mut rgba = Vec::new();
        for y in 0..picture.height {
            for x in 0..picture.width {
                let (fx, fy) = (x as f32, y as f32);
                let corner = fx < left + 3.0 && fy < top + 3.0;
                let in_rectangle =
                    (left..right).contains(&fx) && (top..bottom).contains(&fy) && !corner;
                let in_shadow = (left..right).contains(&fx) && (bottom..bottom + 6.0).contains(&fy);
                let in_letter = (text_x..text_x + size * 5.0).contains(&fx)
                    && (baseline - size * 0.7..baseline).contains(&fy)
                    && (x / 6).is_multiple_of(3);
                rgba.push(if in_rectangle || (with_text && in_letter) {
                    WHITE
                } else if in_shadow && picture.shadow {
                    [20, 20, 20, 255]
                } else {
                    picture.background(x)
                });
            }
        }
        Pixels {
            width: picture.width,
            height: picture.height,
            rgba,
        }
    }

    #[test]
    fn a_complete_picture_passes_either_way_up() {
        let picture = Picture::gradient(320, 180, true);
        let pixels = draw(&picture, true);
        let mut values = json!({});
        picture.check(&pixels, &mut values).expect("the picture");
        assert_eq!(values["readback"]["first_row_is_bottom"], false);
        picture
            .check(&pixels.flipped(), &mut values)
            .expect("the flipped picture");
        assert_eq!(values["readback"]["first_row_is_bottom"], true);
    }

    #[test]
    fn each_missing_part_is_named() {
        let picture = Picture::gradient(320, 180, true);
        let lacks = |pixels: &Pixels| {
            picture
                .check(pixels, &mut json!({}))
                .expect_err("a missing part")
                .detail
        };
        assert!(lacks(&draw(&picture, false)).ends_with("lacks: text"));
        let without_shadow = Picture {
            shadow: false,
            ..picture
        };
        assert!(lacks(&draw(&without_shadow, true)).ends_with("lacks: blurred shadow"));
        let black = Pixels {
            width: 320,
            height: 180,
            rgba: vec![[0; 4]; 320 * 180],
        };
        assert!(lacks(&black).contains("background, rounded rectangle"));
        let white = Pixels {
            width: 320,
            height: 180,
            rgba: vec![WHITE; 320 * 180],
        };
        assert!(
            lacks(&white).contains("rounded rectangle"),
            "no rounded corner on a white image"
        );
    }

    #[test]
    fn rows_are_read_without_their_padding_and_in_either_byte_order() {
        let bytes = [1, 2, 3, 4, 0, 0, 5, 6, 7, 8, 0, 0];
        let pixels = Pixels::from_rows(&bytes, 6, (1, 2), true);
        assert_eq!(pixels.rgba, [[3, 2, 1, 4], [7, 6, 5, 8]]);
        assert_eq!(
            Pixels::from_rows(&bytes, 6, (1, 2), false).at(0, 1),
            [5, 6, 7, 8]
        );
    }

    #[test]
    fn a_solid_pixel_may_differ_by_rounding_only() {
        let mut values = json!({});
        assert!(check_solid([10, 20, 30, 255], [11, 20, 28, 255], &mut values).is_ok());
        assert!(check_solid([10, 20, 30, 255], [30, 20, 10, 255], &mut values).is_err());
        assert_eq!(values["readback"]["actual_rgba"][0], 10);
    }
}
