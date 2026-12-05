mod bitmap;
mod rectangle;
mod text;

use std::{collections::HashMap, rc::Rc};

pub use bitmap::Bitmap;
pub use rectangle::PreparedRectangle;
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::element::{
            Kind,
            memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
        },
    },
    utils::{Logical, Physical, Point, Rectangle, Size, Transform},
};
pub use text::PreparedText;

use super::{drawable::RectangleStyle, drawable_text::TextStyle, image::DecodedImage, text::TextEngine};
use crate::render::elements::{HazelElement, HazelRenderer};

pub struct PreparedImage {
    image: Rc<DecodedImage>,
    buffer: MemoryRenderBuffer,
}

impl PreparedImage {
    fn new(image: &Rc<DecodedImage>) -> Self {
        let idle = image.idle_render_buffers.borrow_mut().pop();
        let buffer = idle.unwrap_or_else(|| {
            let size = (image.width as i32, image.height as i32);
            MemoryRenderBuffer::from_slice(&image.premultiplied_bgra, Fourcc::Argb8888, size, 1, Transform::Normal, None)
        });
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

impl Drop for PreparedImage {
    fn drop(&mut self) {
        self.image.idle_render_buffers.borrow_mut().push(self.buffer.clone());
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

    pub fn image(&mut self, image: &Rc<DecodedImage>) -> &PreparedImage {
        if self.image.as_ref().is_some_and(|prepared| !Rc::ptr_eq(&prepared.image, image)) {
            self.image = None;
        }
        self.image.get_or_insert_with(|| PreparedImage::new(image))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn a_dropped_picture_hands_its_render_buffer_to_the_next_one() {
        let image = Rc::new(DecodedImage { width: 1, height: 1, premultiplied_bgra: vec![0; 4], idle_render_buffers: RefCell::default() });
        let (mut first, mut second) = (PreparedByScale::default(), PreparedByScale::default());
        first.image(&image);
        second.image(&image);
        drop(first);
        assert_eq!(image.idle_render_buffers.borrow().len(), 1);
        PreparedByScale::default().image(&image);
        assert_eq!(image.idle_render_buffers.borrow().len(), 1);
        let mut third = PreparedByScale::default();
        third.image(&image);
        assert!(image.idle_render_buffers.borrow().is_empty());
    }
}
