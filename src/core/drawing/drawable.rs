use std::rc::Rc;

use smithay::{desktop::Window, input::pointer::PointerHandle, output::WeakOutput};

use super::{
    drawable_text::DrawableText,
    image::{DecodedImage, ImageFit},
    pixels::Color,
    placement::{DrawablePlacement, MAXIMUM_SIZE},
    plain_or_animated::PlainOrAnimated,
    window_picture::DrawableWindow,
};
use crate::core::Hazel;

pub const MAXIMUM_BORDER_WIDTH: i32 = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DrawableParent {
    Output(WeakOutput),
    Window(Window),
    Desktop,
    Cursor(PointerHandle<Hazel>),
}

fn rounded_within(value: f64, minimum: i32, maximum: i32) -> i32 {
    if value.is_nan() { 0 } else { value.round().clamp(f64::from(minimum), f64::from(maximum)) as i32 }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RectangleStyle {
    pub fill: Option<Color>,
    pub radius: i32,
    pub border_width: i32,
    pub border_color: Color,
}

#[derive(Clone, Debug)]
pub struct DrawableRect {
    pub placement: DrawablePlacement,
    pub color: Option<PlainOrAnimated<Color>>,
    pub radius: PlainOrAnimated<f64>,
    pub border_width: PlainOrAnimated<f64>,
    pub border_color: PlainOrAnimated<Color>,
}

impl Default for DrawableRect {
    fn default() -> Self {
        Self {
            placement: DrawablePlacement::default(),
            color: None,
            radius: PlainOrAnimated::Plain(0.0),
            border_width: PlainOrAnimated::Plain(0.0),
            border_color: PlainOrAnimated::Plain([0.0, 0.0, 0.0, 1.0]),
        }
    }
}

impl DrawableRect {
    pub fn style_at(&self, now_ms: f64) -> RectangleStyle {
        RectangleStyle {
            fill: self.color.as_ref().map(|color| color.value_at(now_ms)),
            radius: rounded_within(self.radius.value_at(now_ms), 0, MAXIMUM_SIZE),
            border_width: rounded_within(self.border_width.value_at(now_ms), 0, MAXIMUM_BORDER_WIDTH),
            border_color: self.border_color.value_at(now_ms),
        }
    }

    fn settled(&self, now_ms: f64) -> bool {
        self.color.as_ref().is_none_or(|color| color.settled(now_ms))
            && self.radius.settled(now_ms)
            && self.border_width.settled(now_ms)
            && self.border_color.settled(now_ms)
    }
}

#[derive(Clone, Debug)]
pub struct DrawableImage {
    pub placement: DrawablePlacement,
    pub path: String,
    pub image: Rc<DecodedImage>,
    pub fit: ImageFit,
}

impl DrawableImage {
    pub fn new(path: String, image: Rc<DecodedImage>) -> Self {
        Self { placement: DrawablePlacement::default(), path, image, fit: ImageFit::Stretch }
    }
}

#[derive(Clone, Debug)]
pub enum Drawable {
    Rect(DrawableRect),
    Text(DrawableText),
    Image(DrawableImage),
    Window(DrawableWindow),
}

impl Drawable {
    pub const fn placement(&self) -> &DrawablePlacement {
        match self {
            Self::Rect(rect) => &rect.placement,
            Self::Text(text) => &text.placement,
            Self::Image(image) => &image.placement,
            Self::Window(window) => &window.placement,
        }
    }

    pub const fn placement_mut(&mut self) -> &mut DrawablePlacement {
        match self {
            Self::Rect(rect) => &mut rect.placement,
            Self::Text(text) => &mut text.placement,
            Self::Image(image) => &mut image.placement,
            Self::Window(window) => &mut window.placement,
        }
    }

    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Rect(_) => "rect",
            Self::Text(_) => "text",
            Self::Image(_) => "image",
            Self::Window(_) => "window",
        }
    }

    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Rect(_) => "DrawableRect",
            Self::Text(_) => "DrawableText",
            Self::Image(_) => "DrawableImage",
            Self::Window(_) => "DrawableWindow",
        }
    }

    pub fn check(&self) -> Result<(), String> {
        self.placement().check()
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        let content = match self {
            Self::Rect(rect) => rect.settled(now_ms),
            Self::Text(text) => text.color.settled(now_ms),
            Self::Image(_) | Self::Window(_) => true,
        };
        content && self.placement().settled(now_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::drawing::{placement::AxisAnchors, plain_or_animated::PlainOrAnimated::Plain};

    #[test]
    fn an_axis_with_all_three_set_is_refused() {
        let mut drawable = Drawable::Rect(DrawableRect::default());
        drawable.placement_mut().horizontal = AxisAnchors { start: Some(Plain(0.0)), end: Some(Plain(0.0)), length: None };
        drawable.check().unwrap();
        drawable.placement_mut().horizontal.length = Some(Plain(10.0));
        assert!(drawable.check().unwrap_err().contains("clear one with nil"));
    }
}
