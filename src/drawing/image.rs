use std::{cell::RefCell, fmt};

#[cfg(test)]
use std::path::PathBuf;

use smithay::{
    backend::{allocator::Fourcc, renderer::element::memory::MemoryRenderBuffer},
    utils::{Logical, Physical, Rectangle, Size, Transform},
};

use super::{
    pixels::{Color, MAXIMUM_PIXELS},
    vector_image::{OPAQUE_BLACK, Rgba8, VectorImage},
};

pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub content: ImageContent,
    pub idle_render_buffers: RefCell<Vec<IdleRenderBuffer>>,
}

pub enum ImageContent {
    Bitmap(Vec<u8>),
    Vector(VectorImage),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageRendering {
    pub width: u32,
    pub height: u32,
    pub current_color: Rgba8,
}

pub struct IdleRenderBuffer {
    rendering: ImageRendering,
    buffer: MemoryRenderBuffer,
}

const KEPT_IDLE_RENDER_BUFFERS: usize = 8;

impl fmt::Debug for DecodedImage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "DecodedImage({}x{})", self.width, self.height)
    }
}

impl DecodedImage {
    pub fn bitmap(width: u32, height: u32, premultiplied_bgra: Vec<u8>) -> Self {
        Self { width, height, content: ImageContent::Bitmap(premultiplied_bgra), idle_render_buffers: RefCell::default() }
    }

    pub fn vector(vector: VectorImage) -> Self {
        Self { width: vector.width, height: vector.height, content: ImageContent::Vector(vector), idle_render_buffers: RefCell::default() }
    }

    pub fn size(&self) -> Size<f64, Logical> {
        Size::from((f64::from(self.width), f64::from(self.height)))
    }

    pub fn rendering_for_drawing(&self, wanted: ImageRendering) -> ImageRendering {
        match self.content {
            ImageContent::Bitmap(_) => ImageRendering { width: self.width, height: self.height, current_color: OPAQUE_BLACK },
            ImageContent::Vector(_) => within_maximum_pixels(wanted),
        }
    }

    pub fn take_render_buffer(&self, rendering: ImageRendering) -> MemoryRenderBuffer {
        let mut idle = self.idle_render_buffers.borrow_mut();
        if let Some(position) = idle.iter().rposition(|idle| idle.rendering == rendering) {
            return idle.remove(position).buffer;
        }
        let size = (rendering.width as i32, rendering.height as i32);
        let new_buffer = |pixels: &[u8]| MemoryRenderBuffer::from_slice(pixels, Fourcc::Argb8888, size, 1, Transform::Normal, None);
        match &self.content {
            ImageContent::Bitmap(pixels) => new_buffer(pixels),
            ImageContent::Vector(vector) => new_buffer(&vector.premultiplied_bgra(rendering.width, rendering.height, rendering.current_color)),
        }
    }

    pub fn return_render_buffer(&self, rendering: ImageRendering, buffer: MemoryRenderBuffer) {
        let mut idle = self.idle_render_buffers.borrow_mut();
        if idle.len() >= KEPT_IDLE_RENDER_BUFFERS {
            idle.remove(0);
        }
        idle.push(IdleRenderBuffer { rendering, buffer });
    }
}

fn within_maximum_pixels(wanted: ImageRendering) -> ImageRendering {
    let (width, height) = (wanted.width.max(1), wanted.height.max(1));
    let pixels = u64::from(width) * u64::from(height);
    if pixels <= MAXIMUM_PIXELS {
        return ImageRendering { width, height, ..wanted };
    }
    let shrink = (MAXIMUM_PIXELS as f64 / pixels as f64).sqrt();
    let scaled_down = |length: u32| ((f64::from(length) * shrink).floor() as u32).max(1);
    ImageRendering { width: scaled_down(width), height: scaled_down(height), ..wanted }
}

pub fn rendering_to_draw(image: Size<f64, Logical>, source: Rectangle<f64, Logical>, destination: Size<i32, Physical>, current_color: Color) -> ImageRendering {
    let across = f64::from(destination.w) / source.size.w;
    let down = f64::from(destination.h) / source.size.h;
    let length = |natural: f64, per_natural: f64| (natural * per_natural).round().clamp(1.0, f64::from(u32::MAX)) as u32;
    let byte = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0).round() as u8;
    ImageRendering { width: length(image.w, across), height: length(image.h, down), current_color: current_color.map(byte) }
}

#[cfg(test)]
pub fn bitmap_pixels(image: &DecodedImage) -> &[u8] {
    let ImageContent::Bitmap(pixels) = &image.content else { panic!("not a bitmap image") };
    pixels
}

#[cfg(test)]
pub fn empty_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hazel-image-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rectangle<f64, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn the_rendering_is_the_drawn_size_in_physical_pixels() {
        let whole = rect(0.0, 0.0, 24.0, 24.0);
        let rendering = rendering_to_draw(Size::from((24.0, 24.0)), whole, Size::from((64, 48)), [1.0, 0.0, 0.5, 1.0]);
        assert_eq!(rendering, ImageRendering { width: 64, height: 48, current_color: [255, 0, 128, 255] });
    }

    #[test]
    fn a_cropped_source_is_rendered_whole_at_the_scale_it_is_shown() {
        let half = rect(0.0, 0.0, 12.0, 24.0);
        let rendering = rendering_to_draw(Size::from((24.0, 24.0)), half, Size::from((48, 48)), [0.0; 4]);
        assert_eq!((rendering.width, rendering.height), (96, 48));
    }

    #[test]
    fn a_vector_is_never_rendered_over_the_pixel_limit_or_below_one_pixel() {
        let vector = DecodedImage::vector(VectorImage::read(&svg_in_test_dir("limit")).unwrap());
        let huge = vector.rendering_for_drawing(ImageRendering { width: 100_000, height: 50_000, current_color: OPAQUE_BLACK });
        assert!(u64::from(huge.width) * u64::from(huge.height) <= MAXIMUM_PIXELS);
        assert_eq!(huge.width, huge.height * 2);
        assert_eq!(vector.rendering_for_drawing(ImageRendering { width: 0, height: 0, current_color: OPAQUE_BLACK }).width, 1);
    }

    #[test]
    fn a_bitmap_is_always_drawn_at_its_own_size() {
        let bitmap = DecodedImage::bitmap(3, 2, vec![0; 24]);
        let rendering = bitmap.rendering_for_drawing(ImageRendering { width: 90, height: 90, current_color: [9; 4] });
        assert_eq!(rendering, ImageRendering { width: 3, height: 2, current_color: OPAQUE_BLACK });
    }

    fn svg_in_test_dir(name: &str) -> PathBuf {
        let path = empty_test_dir(name).join("shape.svg");
        std::fs::write(&path, r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10"/></svg>"#).unwrap();
        path
    }
}
