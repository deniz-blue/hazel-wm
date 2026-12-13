mod bitmap;
mod rectangle;
mod text;

use std::{collections::HashMap, rc::Rc};

pub use bitmap::Bitmap;
pub use rectangle::PreparedRectangle;
use smithay::{
    backend::renderer::element::{
        Kind,
        memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
    },
    utils::{Logical, Physical, Point, Rectangle, Size},
};
pub use text::PreparedText;

use super::{
    drawable::RectangleStyle,
    drawable_text::TextStyle,
    image::{DecodedImage, ImageRendering},
    text::TextEngine,
};
use crate::render::elements::{HazelElement, HazelRenderer};

pub struct PreparedImage {
    image: Rc<DecodedImage>,
    rendering: ImageRendering,
    buffer: MemoryRenderBuffer,
}

impl PreparedImage {
    fn new(image: &Rc<DecodedImage>, rendering: ImageRendering) -> Self {
        Self { image: image.clone(), rendering, buffer: image.take_render_buffer(rendering) }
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
        let (across, down) = (f64::from(self.rendering.width) / f64::from(self.image.width), f64::from(self.rendering.height) / f64::from(self.image.height));
        let source_in_buffer =
            Rectangle::new(Point::from((source.loc.x * across, source.loc.y * down)), Size::from((source.size.w * across, source.size.h * down)));
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            location.to_f64(),
            &self.buffer,
            Some(alpha),
            Some(source_in_buffer),
            Some(size),
            Kind::Unspecified,
        )
        .ok()
        .map(HazelElement::Memory)
    }
}

impl Drop for PreparedImage {
    fn drop(&mut self) {
        self.image.return_render_buffer(self.rendering, self.buffer.clone());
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
        let prepared = self.texts.entry(scale.to_bits()).or_insert_with(|| PreparedText::new(style, scale, engine));
        if prepared.style != *style {
            *prepared = PreparedText::new(style, scale, engine);
        }
        prepared
    }

    pub fn image(&mut self, image: &Rc<DecodedImage>, wanted: ImageRendering) -> &PreparedImage {
        let rendering = image.rendering_for_drawing(wanted);
        if self.image.as_ref().is_some_and(|prepared| !Rc::ptr_eq(&prepared.image, image) || prepared.rendering != rendering) {
            self.image = None;
        }
        self.image.get_or_insert_with(|| PreparedImage::new(image, rendering))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::{
        image::empty_test_dir,
        vector_image::{OPAQUE_BLACK, VectorImage},
    };

    fn drawn_at(width: u32, height: u32) -> ImageRendering {
        ImageRendering { width, height, current_color: OPAQUE_BLACK }
    }

    fn vector_image(name: &str) -> Rc<DecodedImage> {
        let path = empty_test_dir(name).join("dot.svg");
        std::fs::write(&path, r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><circle cx="4" cy="4" r="4"/></svg>"#).unwrap();
        Rc::new(DecodedImage::vector(VectorImage::read(&path).unwrap()))
    }

    #[test]
    fn a_dropped_picture_hands_its_render_buffer_to_the_next_one() {
        let image = Rc::new(DecodedImage::bitmap(1, 1, vec![0; 4]));
        let (mut first, mut second) = (PreparedByScale::default(), PreparedByScale::default());
        first.image(&image, drawn_at(1, 1));
        second.image(&image, drawn_at(1, 1));
        drop(first);
        assert_eq!(image.idle_render_buffers.borrow().len(), 1);
        PreparedByScale::default().image(&image, drawn_at(1, 1));
        assert_eq!(image.idle_render_buffers.borrow().len(), 1);
        let mut third = PreparedByScale::default();
        third.image(&image, drawn_at(1, 1));
        assert!(image.idle_render_buffers.borrow().is_empty());
    }

    #[test]
    fn a_bitmap_is_not_drawn_again_when_the_drawn_size_changes() {
        let image = Rc::new(DecodedImage::bitmap(1, 1, vec![0; 4]));
        let mut prepared = PreparedByScale::default();
        prepared.image(&image, drawn_at(1, 1));
        prepared.image(&image, drawn_at(50, 50));
        assert!(image.idle_render_buffers.borrow().is_empty());
    }

    #[test]
    fn a_vector_drawn_at_a_new_size_keeps_the_old_size_for_when_it_comes_back() {
        let image = vector_image("prepared-vector-sizes");
        let mut prepared = PreparedByScale::default();
        prepared.image(&image, drawn_at(8, 8));
        prepared.image(&image, drawn_at(16, 16));
        assert_eq!(image.idle_render_buffers.borrow().len(), 1);
        prepared.image(&image, drawn_at(8, 8));
        assert_eq!(image.idle_render_buffers.borrow().len(), 1);
        assert_eq!(prepared.image.as_ref().unwrap().rendering.width, 8);
    }

    #[test]
    fn a_vector_morphing_through_many_sizes_keeps_only_a_few_idle_renders() {
        let image = vector_image("prepared-vector-morph");
        let mut prepared = PreparedByScale::default();
        for size in 1..40 {
            prepared.image(&image, drawn_at(size, size));
        }
        assert!(image.idle_render_buffers.borrow().len() <= 8);
    }
}
