use smithay::utils::{Physical, Point};
use tracing::warn;

use super::bitmap::{Bitmap, too_many_pixels};
use crate::{
    core::drawing::{drawable_text::TextStyle, pixels::logical_length_holding, text::TextEngine},
    render::elements::{HazelElement, HazelRenderer},
};

pub struct PreparedText {
    pub(super) style: TextStyle,
    bitmap: Option<Bitmap>,
}

impl PreparedText {
    pub(super) fn new(style: &TextStyle, scale: f64, engine: &mut TextEngine) -> Self {
        Self { style: style.clone(), bitmap: rasterized_text(style, scale, engine) }
    }

    pub const fn bitmap(&self) -> Option<&Bitmap> {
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

fn rasterized_text(style: &TextStyle, scale: f64, engine: &mut TextEngine) -> Option<Bitmap> {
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
