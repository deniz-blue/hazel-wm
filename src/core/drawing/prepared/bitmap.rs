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

use crate::{
    core::drawing::pixels::{MAXIMUM_PIXELS, logical_length_holding},
    render::elements::{HazelElement, HazelRenderer},
};

pub struct Bitmap {
    buffer: MemoryRenderBuffer,
    #[cfg(test)]
    pub(super) pixels: Vec<u8>,
    logical: Size<i32, Logical>,
    pub(super) physical: Size<i32, Physical>,
}

impl Bitmap {
    pub(super) fn new(pixels: &[u8], physical: (u32, u32), scale: f64) -> Self {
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

    pub const fn logical_size(&self) -> Size<i32, Logical> {
        self.logical
    }

    pub(super) fn element<R>(&self, renderer: &mut R, location: Point<i32, Physical>, alpha: f32) -> Option<HazelElement<R>>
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

pub(super) fn too_many_pixels(width: u32, height: u32) -> bool {
    u64::from(width) * u64::from(height) > MAXIMUM_PIXELS
}
