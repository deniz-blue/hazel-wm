use std::{collections::HashMap, rc::Rc};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Color32F,
            element::{
                Id, Kind,
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
                solid::SolidColorRenderElement,
            },
            utils::CommitCounter,
        },
    },
    utils::{Logical, Physical, Point, Rectangle, Size, Transform},
};
use tracing::warn;

use super::{
    drawable::RectangleStyle,
    drawable_text::TextStyle,
    image::DecodedImage,
    pixels::{MAXIMUM_PIXELS, RoundedRectangle, logical_length_holding},
    text::TextEngine,
};
use crate::core::render::{HazelElement, HazelRenderer};

pub struct Bitmap {
    buffer: MemoryRenderBuffer,
    #[cfg(test)]
    pixels: Vec<u8>,
    logical: Size<i32, Logical>,
    physical: Size<i32, Physical>,
}

impl Bitmap {
    fn new(pixels: &[u8], physical: (u32, u32), scale: f64) -> Self {
        let size = (physical.0 as i32, physical.1 as i32);
        let logical = (logical_length_holding(physical.0, scale).0, logical_length_holding(physical.1, scale).0);
        Self {
            buffer: MemoryRenderBuffer::from_slice(pixels, Fourcc::Argb8888, size, 1, Transform::Normal, None),
            #[cfg(test)]
            pixels: pixels.to_vec(),
            logical: Size::from(logical),
            physical: Size::from(size),
        }
    }

    pub fn logical_size(&self) -> Size<i32, Logical> {
        self.logical
    }

    fn element<R>(&self, renderer: &mut R, location: Point<i32, Physical>, alpha: f32) -> Option<HazelElement<R>>
    where
        R: HazelRenderer,
        R::TextureId: Send + Clone + 'static,
    {
        let source = Rectangle::<f64, Logical>::from_size(Size::from((f64::from(self.physical.w), f64::from(self.physical.h))));
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            location.to_f64(),
            &self.buffer,
            Some(alpha),
            Some(source),
            Some(self.logical),
            Kind::Unspecified,
        )
        .ok()
        .map(HazelElement::Memory)
    }
}

fn too_many_pixels(width: u32, height: u32) -> bool {
    u64::from(width) * u64::from(height) > MAXIMUM_PIXELS
}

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
    style: RectangleStyle,
    scale: f64,
    slices: Option<Slices>,
    whole: Option<(Size<i32, Physical>, Bitmap)>,
    bitmaps_drawn: u32,
}

impl PreparedRectangle {
    fn new(style: &RectangleStyle, scale: f64) -> Self {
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

pub struct PreparedText {
    style: TextStyle,
    bitmap: Option<Bitmap>,
}

impl PreparedText {
    pub fn bitmap(&self) -> Option<&Bitmap> {
        self.bitmap.as_ref()
    }

    pub fn element<R>(&self, renderer: &mut R, location: Point<i32, Physical>, alpha: f32) -> Option<HazelElement<R>>
    where
        R: HazelRenderer,
        R::TextureId: Send + Clone + 'static,
    {
        self.bitmap.as_ref()?.element(renderer, location, alpha)
    }
}

fn prepare_text(style: &TextStyle, scale: f64, engine: &mut TextEngine) -> Option<Bitmap> {
    let shown = match engine.measure(&style.text, &style.font, style.width_limit()) {
        Ok(metrics) => metrics.shown,
        Err(error) => {
            warn!("not drawing text: {error}");
            return None;
        }
    };
    let extent = match engine.extent(&shown, &style.font, scale as f32) {
        Ok(extent) if extent.0 >= 1.0 => extent,
        Ok(_) => return None,
        Err(error) => {
            warn!("not drawing text: {error}");
            return None;
        }
    };
    let (_, width) = logical_length_holding(extent.0.ceil() as u32, scale);
    let (_, height) = logical_length_holding(extent.1.ceil() as u32, scale);
    if too_many_pixels(width, height) {
        warn!("not drawing text at scale {scale}: too many pixels");
        return None;
    }
    match engine.rasterize(&shown, &style.font, style.color, scale as f32, (width, height), style.align_x) {
        Ok(text) => Some(Bitmap::new(&text.pixels, (text.width, text.height), scale)),
        Err(error) => {
            warn!("not drawing text: {error}");
            None
        }
    }
}

pub struct PreparedImage {
    image: Rc<DecodedImage>,
    buffer: MemoryRenderBuffer,
}

impl PreparedImage {
    fn new(image: &Rc<DecodedImage>) -> Self {
        let size = (image.width as i32, image.height as i32);
        let buffer = MemoryRenderBuffer::from_slice(&image.premultiplied_bgra, Fourcc::Argb8888, size, 1, Transform::Normal, None);
        Self { image: image.clone(), buffer }
    }

    pub fn element<R>(
        &self,
        renderer: &mut R,
        location: Point<i32, Physical>,
        source: Rectangle<f64, Logical>,
        size: Size<i32, Logical>,
        alpha: f32,
    ) -> Option<HazelElement<R>>
    where
        R: HazelRenderer,
        R::TextureId: Send + Clone + 'static,
    {
        MemoryRenderBufferRenderElement::from_buffer(renderer, location.to_f64(), &self.buffer, Some(alpha), Some(source), Some(size), Kind::Unspecified)
            .ok()
            .map(HazelElement::Memory)
    }
}

#[derive(Default)]
pub struct PreparedByScale {
    rectangles: HashMap<u64, PreparedRectangle>,
    texts: HashMap<u64, PreparedText>,
    image: Option<PreparedImage>,
}

impl PreparedByScale {
    pub fn rectangle(&mut self, scale: f64, style: &RectangleStyle) -> &mut PreparedRectangle {
        let prepared = self.rectangles.entry(scale.to_bits()).or_insert_with(|| PreparedRectangle::new(style, scale));
        if prepared.style != *style {
            *prepared = PreparedRectangle::new(style, scale);
        }
        prepared
    }

    pub fn text(&mut self, scale: f64, style: &TextStyle, engine: &mut TextEngine) -> &PreparedText {
        let prepared = self.texts.entry(scale.to_bits()).or_insert_with(|| PreparedText { style: style.clone(), bitmap: prepare_text(style, scale, engine) });
        if prepared.style != *style {
            *prepared = PreparedText { style: style.clone(), bitmap: prepare_text(style, scale, engine) };
        }
        prepared
    }

    pub fn image(&mut self, image: &Rc<DecodedImage>) -> &PreparedImage {
        if self.image.as_ref().is_none_or(|prepared| !Rc::ptr_eq(&prepared.image, image)) {
            self.image = Some(PreparedImage::new(image));
        }
        self.image.as_ref().expect("prepared above")
    }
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
