use smithay::{
    backend::renderer::{
        Color32F,
        element::{Id, Kind, solid::SolidColorRenderElement},
        utils::CommitCounter,
    },
    utils::{Physical, Point, Rectangle, Size},
};

use tracing::warn;

use super::bitmap::{Bitmap, too_many_pixels};
use crate::core::{
    drawing::{
        drawable::RectangleStyle,
        pixels::{RoundedRectangle, logical_length_holding},
    },
    render::{HazelElement, HazelRenderer},
};

fn is_clear(pixel: [u8; 4]) -> bool {
    pixel == [0; 4]
}

struct Run {
    id: Id,
    offset: i32,
    thickness: i32,
    pixel: [u8; 4],
}

fn runs(pixels: impl Iterator<Item = [u8; 4]>) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for (offset, pixel) in pixels.enumerate() {
        match runs.last_mut() {
            Some(run) if run.pixel == pixel && run.offset + run.thickness == offset as i32 => run.thickness += 1,
            _ => runs.push(Run { id: Id::new(), offset: offset as i32, thickness: 1, pixel }),
        }
    }
    runs.retain(|run| !is_clear(run.pixel));
    runs
}

struct SliceKey {
    radius_bits: u32,
    corner: u32,
}

struct Slices {
    key: SliceKey,
    corner: i32,
    corners: [Bitmap; 4],
    top: Vec<Run>,
    bottom: Vec<Run>,
    left: Vec<Run>,
    right: Vec<Run>,
    middle: Option<(Id, [u8; 4])>,
}

impl Slices {
    fn new(key: SliceKey, style: &RectangleStyle, border_width: f32, scale: f64) -> Self {
        let corner = key.corner;
        let model = RoundedRectangle {
            width: 2 * corner + 1,
            height: 2 * corner + 1,
            radius: f32::from_bits(key.radius_bits),
            border_width,
            fill: style.fill,
            border: style.border_color,
        };
        let far = corner + 1;
        let tile = |left, top| Bitmap::new(&model.region_pixels(left, top, corner, corner), (corner, corner), scale);
        let middle = model.pixel(corner, corner);
        Self {
            corners: [tile(0, 0), tile(far, 0), tile(0, far), tile(far, far)],
            top: runs((0..corner).map(|row| model.pixel(corner, row))),
            bottom: runs((0..corner).map(|row| model.pixel(corner, far + row))),
            left: runs((0..corner).map(|column| model.pixel(column, corner))),
            right: runs((0..corner).map(|column| model.pixel(far + column, corner))),
            middle: (!is_clear(middle)).then(|| (Id::new(), middle)),
            corner: corner as i32,
            key,
        }
    }
}

enum RectanglePiece<'a> {
    Solid { id: &'a Id, area: Rectangle<i32, Physical>, pixel: [u8; 4] },
    Bitmap { bitmap: &'a Bitmap, location: Point<i32, Physical> },
}

pub struct PreparedRectangle {
    pub(super) style: RectangleStyle,
    scale: f64,
    slices: Option<Slices>,
    whole: Option<(Size<i32, Physical>, Bitmap)>,
    bitmaps_drawn: u32,
}

impl PreparedRectangle {
    pub(super) fn new(style: &RectangleStyle, scale: f64) -> Self {
        Self { style: style.clone(), scale, slices: None, whole: None, bitmaps_drawn: 0 }
    }

    fn border_width(&self) -> f32 {
        if self.style.border_width > 0 { (self.style.border_width as f32 * self.scale as f32).max(1.0) } else { 0.0 }
    }

    fn pieces(&mut self, size: Size<i32, Physical>) -> Vec<RectanglePiece<'_>> {
        let (width, height) = (size.w.max(0) as u32, size.h.max(0) as u32);
        if width == 0 || height == 0 {
            return Vec::new();
        }
        let border_width = self.border_width();
        let radius = (self.style.radius as f32 * self.scale as f32).clamp(0.0, width.min(height) as f32 / 2.0);
        let needed = radius.max(border_width).ceil() as u32;
        let corner = if needed == 0 { 0 } else { logical_length_holding(needed, self.scale).1 };
        let border_fills_it = border_width >= width as f32 / 2.0 || border_width >= height as f32 / 2.0;
        if 2 * corner > width || 2 * corner > height || border_fills_it {
            return self.whole_pieces(size, radius, border_width);
        }
        if too_many_pixels(2 * corner, 2 * corner) {
            warn!("not drawing a rectangle with {corner}px corners at scale {}: too many pixels", self.scale);
            return Vec::new();
        }
        let key = SliceKey { radius_bits: radius.to_bits(), corner };
        let stale = self.slices.as_ref().is_none_or(|slices| slices.key.radius_bits != key.radius_bits || slices.key.corner != key.corner);
        if stale {
            self.bitmaps_drawn += 1;
            self.slices = Some(Slices::new(key, &self.style, border_width, self.scale));
        }
        let slices = self.slices.as_ref().expect("prepared above");
        sliced_pieces(slices, size)
    }

    fn whole_pieces(&mut self, size: Size<i32, Physical>, radius: f32, border_width: f32) -> Vec<RectanglePiece<'_>> {
        let (width, height) = (size.w as u32, size.h as u32);
        if too_many_pixels(width, height) {
            warn!("not drawing a {width}x{height} rectangle at scale {}: too many pixels", self.scale);
            return Vec::new();
        }
        if self.whole.as_ref().is_none_or(|(drawn, _)| *drawn != size) {
            self.bitmaps_drawn += 1;
            let pixels = RoundedRectangle { width, height, radius, border_width, fill: self.style.fill, border: self.style.border_color }.pixels();
            self.whole = Some((size, Bitmap::new(&pixels, (width, height), self.scale)));
        }
        let (_, bitmap) = self.whole.as_ref().expect("prepared above");
        vec![RectanglePiece::Bitmap { bitmap, location: Point::default() }]
    }

    pub fn elements<R>(&mut self, renderer: &mut R, area: Rectangle<i32, Physical>, alpha: f32) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        R::TextureId: Send + Clone + 'static,
    {
        self.pieces(area.size)
            .into_iter()
            .filter_map(|piece| match piece {
                RectanglePiece::Solid { id, area: piece_area, pixel } => {
                    let [blue, green, red, alpha_byte] = pixel.map(|channel| f32::from(channel) / 255.0);
                    let color = Color32F::new(red, green, blue, alpha_byte) * alpha;
                    let placed = Rectangle::new(area.loc + piece_area.loc, piece_area.size);
                    Some(HazelElement::Solid(SolidColorRenderElement::new(id.clone(), placed, CommitCounter::default(), color, Kind::Unspecified)))
                }
                RectanglePiece::Bitmap { bitmap, location } => bitmap.element(renderer, area.loc + location, alpha),
            })
            .collect()
    }
}

fn sliced_pieces(slices: &Slices, size: Size<i32, Physical>) -> Vec<RectanglePiece<'_>> {
    let (width, height, corner) = (size.w, size.h, slices.corner);
    let (across, down) = (width - 2 * corner, height - 2 * corner);
    let area = |x: i32, y: i32, w: i32, h: i32| Rectangle::<i32, Physical>::new((x, y).into(), (w, h).into());
    let mut pieces = Vec::new();
    if corner > 0 {
        let places = [(0, 0), (width - corner, 0), (0, height - corner), (width - corner, height - corner)];
        for (bitmap, (x, y)) in slices.corners.iter().zip(places) {
            pieces.push(RectanglePiece::Bitmap { bitmap, location: Point::from((x, y)) });
        }
    }
    if across > 0 {
        for run in &slices.top {
            pieces.push(RectanglePiece::Solid { id: &run.id, area: area(corner, run.offset, across, run.thickness), pixel: run.pixel });
        }
        for run in &slices.bottom {
            pieces.push(RectanglePiece::Solid { id: &run.id, area: area(corner, height - corner + run.offset, across, run.thickness), pixel: run.pixel });
        }
    }
    if down > 0 {
        for run in &slices.left {
            pieces.push(RectanglePiece::Solid { id: &run.id, area: area(run.offset, corner, run.thickness, down), pixel: run.pixel });
        }
        for run in &slices.right {
            pieces.push(RectanglePiece::Solid { id: &run.id, area: area(width - corner + run.offset, corner, run.thickness, down), pixel: run.pixel });
        }
    }
    if let (Some((id, pixel)), true) = (&slices.middle, across > 0 && down > 0) {
        pieces.push(RectanglePiece::Solid { id, area: area(corner, corner, across, down), pixel: *pixel });
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::drawing::pixels::BYTES_PER_PIXEL;

    const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
    const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
    const SEE_THROUGH: [f32; 4] = [0.2, 0.8, 0.4, 0.5];

    fn style(radius: i32, border_width: i32, fill: Option<[f32; 4]>) -> RectangleStyle {
        RectangleStyle { fill, radius, border_width, border_color: BLUE }
    }

    fn composed(prepared: &mut PreparedRectangle, width: i32, height: i32) -> Vec<u8> {
        let stride = width as usize * BYTES_PER_PIXEL;
        let mut canvas = vec![0; stride * height as usize];
        let mut put = |x: i32, y: i32, pixel: [u8; 4]| {
            let offset = y as usize * stride + x as usize * BYTES_PER_PIXEL;
            assert_eq!(canvas[offset..offset + 4], [0; 4], "two pieces cover {x},{y}");
            canvas[offset..offset + 4].copy_from_slice(&pixel);
        };
        for piece in prepared.pieces(Size::from((width, height))) {
            match piece {
                RectanglePiece::Solid { area, pixel, .. } => {
                    for y in area.loc.y..area.loc.y + area.size.h {
                        for x in area.loc.x..area.loc.x + area.size.w {
                            put(x, y, pixel);
                        }
                    }
                }
                RectanglePiece::Bitmap { bitmap, location } => {
                    for y in 0..bitmap.physical.h {
                        for x in 0..bitmap.physical.w {
                            let offset = (y * bitmap.physical.w + x) as usize * BYTES_PER_PIXEL;
                            let pixel: [u8; 4] = bitmap.pixels[offset..offset + 4].try_into().unwrap();
                            if !is_clear(pixel) {
                                put(location.x + x, location.y + y, pixel);
                            }
                        }
                    }
                }
            }
        }
        canvas
    }

    fn whole_bitmap(style: &RectangleStyle, width: i32, height: i32, scale: f64) -> Vec<u8> {
        let border_width = if style.border_width > 0 { (style.border_width as f32 * scale as f32).max(1.0) } else { 0.0 };
        let radius = (style.radius as f32 * scale as f32).clamp(0.0, width.min(height) as f32 / 2.0);
        RoundedRectangle { width: width as u32, height: height as u32, radius, border_width, fill: style.fill, border: style.border_color }.pixels()
    }

    #[test]
    fn slices_put_together_give_the_same_pixels_as_one_bitmap() {
        let styles = [
            style(0, 0, Some(RED)),
            style(0, 2, None),
            style(0, 3, Some(SEE_THROUGH)),
            style(6, 0, Some(RED)),
            style(6, 2, Some(RED)),
            style(8, 1, None),
            style(100, 1, Some(SEE_THROUGH)),
            style(3, 7, Some(RED)),
        ];
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for style in &styles {
                for (width, height) in [(203, 101), (40, 24), (61, 33), (9, 9), (3, 50)] {
                    let mut prepared = PreparedRectangle::new(style, scale);
                    let expected = whole_bitmap(style, width, height, scale);
                    let composed = composed(&mut prepared, width, height);
                    assert!(composed == expected, "{style:?} {width}x{height} at {scale}");
                }
            }
        }
    }

    #[test]
    fn resizing_a_rectangle_draws_no_new_bitmaps() {
        for style in [style(6, 2, Some(RED)), style(0, 2, None), style(0, 0, Some(RED))] {
            let mut prepared = PreparedRectangle::new(&style, 1.25);
            prepared.pieces(Size::from((300, 200)));
            let drawn = prepared.bitmaps_drawn;
            for width in 100..400 {
                prepared.pieces(Size::from((width, 150 + width / 3)));
            }
            assert_eq!(prepared.bitmaps_drawn, drawn, "{style:?}");
        }
    }

    #[test]
    fn a_pill_redraws_its_corners_only_when_its_short_side_changes() {
        let mut prepared = PreparedRectangle::new(&style(100, 0, Some(RED)), 1.0);
        prepared.pieces(Size::from((200, 30)));
        prepared.pieces(Size::from((260, 30)));
        assert_eq!(prepared.bitmaps_drawn, 1);
        prepared.pieces(Size::from((260, 32)));
        assert_eq!(prepared.bitmaps_drawn, 2);
    }

    #[test]
    fn a_border_without_fill_is_drawn_with_solid_edges_and_an_empty_middle() {
        let mut prepared = PreparedRectangle::new(&style(0, 2, None), 1.0);
        let pieces = prepared.pieces(Size::from((800, 600)));
        assert!(pieces.iter().all(|piece| matches!(piece, RectanglePiece::Solid { .. } | RectanglePiece::Bitmap { .. })));
        let solid_area: i32 = pieces
            .iter()
            .map(|piece| match piece {
                RectanglePiece::Solid { area, .. } => area.size.w * area.size.h,
                RectanglePiece::Bitmap { bitmap, .. } => bitmap.physical.w * bitmap.physical.h,
            })
            .sum();
        assert_eq!(solid_area, 800 * 600 - 796 * 596);
    }
}
