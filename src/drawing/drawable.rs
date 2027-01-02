use std::rc::Rc;

use smithay::{input::pointer::PointerHandle, output::WeakOutput};

use super::{
    align::{Align, CENTRE},
    container::DrawableContainer,
    drawable_text::DrawableText,
    image::DecodedImage,
    image_fit::ImageFit,
    pixels::Color,
    placement::{DrawablePlacement, MAXIMUM_SIZE},
    plain_or_animated::PlainOrAnimated,
    store::SharedDrawable,
    window_picture::DrawableWindow,
};
use crate::{compositor::Hazel, window::weak_window_ref::WeakWindowRef};

pub const MAXIMUM_BORDER_WIDTH: i32 = 4096;

#[derive(Clone)]
pub struct ContainerParent(pub SharedDrawable);

impl PartialEq for ContainerParent {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for ContainerParent {}

impl std::fmt::Debug for ContainerParent {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "ContainerParent({:p})", Rc::as_ptr(&self.0))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DrawableParent {
    Output(WeakOutput),
    Window(WeakWindowRef),
    Desktop,
    Cursor(PointerHandle<Hazel>),
    Container(ContainerParent),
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
    pub align: Align,
    pub current_color: PlainOrAnimated<Color>,
}

impl DrawableImage {
    pub fn new(path: String, image: Rc<DecodedImage>) -> Self {
        Self {
            placement: DrawablePlacement::default(),
            path,
            image,
            fit: ImageFit::Stretch,
            align: PlainOrAnimated::Plain(CENTRE),
            current_color: PlainOrAnimated::Plain([0.0, 0.0, 0.0, 1.0]),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Drawable {
    Rect(DrawableRect),
    Text(DrawableText),
    Image(DrawableImage),
    Window(DrawableWindow),
    Container(DrawableContainer),
}

impl Drawable {
    pub const fn placement(&self) -> &DrawablePlacement {
        match self {
            Self::Rect(rect) => &rect.placement,
            Self::Text(text) => &text.placement,
            Self::Image(image) => &image.placement,
            Self::Window(window) => &window.placement,
            Self::Container(container) => &container.placement,
        }
    }

    pub const fn placement_mut(&mut self) -> &mut DrawablePlacement {
        match self {
            Self::Rect(rect) => &mut rect.placement,
            Self::Text(text) => &mut text.placement,
            Self::Image(image) => &mut image.placement,
            Self::Window(window) => &mut window.placement,
            Self::Container(container) => &mut container.placement,
        }
    }

    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Rect(_) => "rect",
            Self::Text(_) => "text",
            Self::Image(_) => "image",
            Self::Window(_) => "window",
            Self::Container(_) => "container",
        }
    }

    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Rect(_) => "DrawableRect",
            Self::Text(_) => "DrawableText",
            Self::Image(_) => "DrawableImage",
            Self::Window(_) => "DrawableWindow",
            Self::Container(_) => "DrawableContainer",
        }
    }

    pub fn check(&self) -> Result<(), String> {
        self.placement().check()
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        let content = match self {
            Self::Rect(rect) => rect.settled(now_ms),
            Self::Text(text) => text.color.settled(now_ms) && text.align.settled(now_ms),
            Self::Image(image) => image.align.settled(now_ms) && image.current_color.settled(now_ms),
            Self::Window(picture) => picture.align.settled(now_ms),
            Self::Container(container) => container.settled(now_ms),
        };
        content && self.placement().settled(now_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::{placement::AxisAnchors, plain_or_animated::PlainOrAnimated::Plain};

    #[test]
    fn an_axis_with_all_three_set_is_refused() {
        let mut drawable = Drawable::Rect(DrawableRect::default());
        drawable.placement_mut().horizontal = AxisAnchors { start: Some(Plain(0.0)), end: Some(Plain(0.0)), length: None };
        drawable.check().unwrap();
        drawable.placement_mut().horizontal.length = Some(Plain(10.0));
        assert!(drawable.check().unwrap_err().contains("clear one with nil"));
    }
}
