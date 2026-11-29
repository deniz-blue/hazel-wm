use std::{cell::Cell, rc::Rc};

use smithay::{
    desktop::Window,
    input::pointer::PointerHandle,
    output::WeakOutput,
    utils::{Logical, Point, Rectangle, Size},
    wayland::shell::wlr_layer::Layer,
};

use super::{
    image::{DecodedImage, ImageFit},
    pixels::Color,
    text::{FontSpec, TextWidthLimit},
    window_picture::DrawableWindow,
};
use crate::core::{
    Hazel,
    animation::{animated::Animated, value::Value},
};

pub const MAXIMUM_SIZE: i32 = 16384;
pub const MAXIMUM_OFFSET: i32 = 16384;
pub const MAXIMUM_BORDER_WIDTH: i32 = 4096;
pub const MAXIMUM_FONT_SIZE: f32 = 1024.0;

#[derive(Clone, Debug, PartialEq)]
pub enum DrawableParent {
    Output(WeakOutput),
    Window(Window),
    Desktop,
    Cursor(PointerHandle<Hazel>),
}

pub trait Animatable: Copy {
    fn into_value(self) -> Value;
    fn from_value(value: Value) -> Self;
}

impl Animatable for f64 {
    fn into_value(self) -> Value {
        Value::number(self)
    }

    fn from_value(value: Value) -> Self {
        value.as_number()
    }
}

impl Animatable for Color {
    fn into_value(self) -> Value {
        Value::color_from_srgba(self)
    }

    fn from_value(value: Value) -> Self {
        value.as_srgba()
    }
}

#[derive(Clone, Debug)]
pub enum PlainOrAnimated<T> {
    Plain(T),
    Animated(Animated),
}

impl<T: Animatable> PlainOrAnimated<T> {
    pub fn value_at(&self, now_ms: f64) -> T {
        match self {
            Self::Plain(value) => *value,
            Self::Animated(animation) => T::from_value(animation.value_at(now_ms)),
        }
    }

    pub fn animation(&self) -> Animated {
        match self {
            Self::Plain(value) => Animated::fixed(value.into_value()),
            Self::Animated(animation) => animation.clone(),
        }
    }

    pub fn animated_from(previous: Option<&Self>, animation: Animated, resting: T, now_ms: f64) -> Self {
        let (from, velocity) = match previous {
            Some(Self::Animated(previous)) => (previous.value_at(now_ms), previous.velocity_at(now_ms)),
            Some(Self::Plain(value)) => (value.into_value(), Value::zero(animation.kind())),
            None => (resting.into_value(), Value::zero(animation.kind())),
        };
        animation.start_once(from, velocity, now_ms);
        Self::Animated(animation)
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        match self {
            Self::Plain(_) => true,
            Self::Animated(animation) => animation.settled(now_ms),
        }
    }
}

fn rounded_within(value: f64, minimum: i32, maximum: i32) -> i32 {
    if value.is_nan() { 0 } else { value.round().clamp(f64::from(minimum), f64::from(maximum)) as i32 }
}

fn clamped_within(value: f64, minimum: i32, maximum: i32) -> f64 {
    if value.is_nan() { 0.0 } else { value.clamp(f64::from(minimum), f64::from(maximum)) }
}

#[derive(Clone, Debug, Default)]
pub struct AxisAnchors {
    pub start: Option<PlainOrAnimated<f64>>,
    pub end: Option<PlainOrAnimated<f64>>,
    pub length: Option<PlainOrAnimated<f64>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AxisOffsets {
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub length: Option<f64>,
}

impl AxisAnchors {
    pub fn offsets_at(&self, now_ms: f64) -> AxisOffsets {
        let offset = |anchor: &Option<PlainOrAnimated<f64>>| {
            anchor.as_ref().map(|anchor| clamped_within(anchor.value_at(now_ms), -MAXIMUM_OFFSET, MAXIMUM_OFFSET))
        };
        AxisOffsets {
            start: offset(&self.start),
            end: offset(&self.end),
            length: self.length.as_ref().map(|length| clamped_within(length.value_at(now_ms), 0, MAXIMUM_SIZE)),
        }
    }

    fn all_set(&self) -> bool {
        self.start.is_some() && self.end.is_some() && self.length.is_some()
    }

    fn settled(&self, now_ms: f64) -> bool {
        [&self.start, &self.end, &self.length].iter().all(|anchor| anchor.as_ref().is_none_or(|anchor| anchor.settled(now_ms)))
    }
}

impl AxisOffsets {
    pub fn resolve(&self, parent_length: f64, natural_length: f64) -> (f64, f64) {
        match (self.start, self.end, self.length) {
            (Some(start), Some(end), _) => (start, (parent_length - start - end).max(0.0)),
            (Some(start), None, Some(length)) => (start, length),
            (None, Some(end), Some(length)) => (parent_length - end - length, length),
            (Some(start), None, None) => (start, natural_length),
            (None, Some(end), None) => (parent_length - end - natural_length, natural_length),
            (None, None, Some(length)) => (0.0, length),
            (None, None, None) => (0.0, natural_length),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RectangleStyle {
    pub fill: Option<Color>,
    pub radius: i32,
    pub border_width: i32,
    pub border_color: Color,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    pub fn offset(self, box_width: f64, text_width: f64) -> f64 {
        match self {
            Self::Left => 0.0,
            Self::Center => (box_width - text_width) / 2.0,
            Self::Right => box_width - text_width,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    pub text: String,
    pub font: FontSpec,
    pub color: Color,
    pub max_width: Option<i32>,
    pub wrap: bool,
    pub align: TextAlign,
}

impl TextStyle {
    pub fn width_limit(&self) -> TextWidthLimit {
        match self.max_width {
            None => TextWidthLimit::None,
            Some(width) if self.wrap => TextWidthLimit::WrapLines(width as f32),
            Some(width) => TextWidthLimit::CutWithEllipsis(width as f32),
        }
    }
}

#[derive(Clone, Debug)]
pub struct DrawablePlacement {
    pub horizontal: AxisAnchors,
    pub vertical: AxisAnchors,
    pub z: i32,
    pub layer: Option<Layer>,
    pub visible: bool,
    pub last_drawn_area: Cell<Option<Rectangle<f64, Logical>>>,
}

impl Default for DrawablePlacement {
    fn default() -> Self {
        Self { horizontal: AxisAnchors::default(), vertical: AxisAnchors::default(), z: 0, layer: None, visible: true, last_drawn_area: Cell::new(None) }
    }
}

impl DrawablePlacement {
    pub fn layer_or_default(&self) -> Layer {
        self.layer.unwrap_or(Layer::Top)
    }

    pub fn anchors_end(&self) -> bool {
        self.horizontal.end.is_some() || self.vertical.end.is_some()
    }

    pub fn area_at(&self, now_ms: f64, parent: Rectangle<f64, Logical>, natural: Size<f64, Logical>) -> Rectangle<f64, Logical> {
        let (x, width) = self.horizontal.offsets_at(now_ms).resolve(parent.size.w, natural.w);
        let (y, height) = self.vertical.offsets_at(now_ms).resolve(parent.size.h, natural.h);
        Rectangle::new(parent.loc + Point::from((x, y)), Size::from((width, height)))
    }

    pub fn text_location_at(&self, now_ms: f64, parent: Rectangle<f64, Logical>, text_size: Size<f64, Logical>, align: TextAlign) -> Point<f64, Logical> {
        let area = self.area_at(now_ms, parent, text_size);
        area.loc + Point::from((align.offset(area.size.w, text_size.w), 0.0))
    }

    pub fn drawn_area(&self) -> Option<Rectangle<f64, Logical>> {
        self.last_drawn_area.get().filter(|_| self.visible)
    }

    fn check(&self) -> Result<(), String> {
        for (axis, [start, end, length]) in [(&self.horizontal, ["left", "right", "width"]), (&self.vertical, ["top", "bottom", "height"])] {
            if axis.all_set() {
                return Err(format!("{start}, {end} and {length} cannot all be set; clear one with nil"));
            }
        }
        Ok(())
    }

    fn settled(&self, now_ms: f64) -> bool {
        self.horizontal.settled(now_ms) && self.vertical.settled(now_ms)
    }
}

#[derive(Clone, Debug)]
pub struct DrawableRect {
    pub placement: DrawablePlacement,
    pub fill: Option<PlainOrAnimated<Color>>,
    pub radius: PlainOrAnimated<f64>,
    pub border_width: PlainOrAnimated<f64>,
    pub border_color: PlainOrAnimated<Color>,
}

impl Default for DrawableRect {
    fn default() -> Self {
        Self {
            placement: DrawablePlacement::default(),
            fill: None,
            radius: PlainOrAnimated::Plain(0.0),
            border_width: PlainOrAnimated::Plain(0.0),
            border_color: PlainOrAnimated::Plain([0.0, 0.0, 0.0, 1.0]),
        }
    }
}

impl DrawableRect {
    pub fn style_at(&self, now_ms: f64) -> RectangleStyle {
        RectangleStyle {
            fill: self.fill.as_ref().map(|fill| fill.value_at(now_ms)),
            radius: rounded_within(self.radius.value_at(now_ms), 0, MAXIMUM_SIZE),
            border_width: rounded_within(self.border_width.value_at(now_ms), 0, MAXIMUM_BORDER_WIDTH),
            border_color: self.border_color.value_at(now_ms),
        }
    }

    fn settled(&self, now_ms: f64) -> bool {
        self.fill.as_ref().is_none_or(|fill| fill.settled(now_ms))
            && self.radius.settled(now_ms)
            && self.border_width.settled(now_ms)
            && self.border_color.settled(now_ms)
    }
}

#[derive(Clone, Debug)]
pub struct DrawableText {
    pub placement: DrawablePlacement,
    pub text: String,
    pub font: FontSpec,
    pub color: PlainOrAnimated<Color>,
    pub max_width: Option<i32>,
    pub wrap: bool,
    pub align: TextAlign,
}

impl Default for DrawableText {
    fn default() -> Self {
        Self {
            placement: DrawablePlacement::default(),
            text: String::new(),
            font: FontSpec::default(),
            color: PlainOrAnimated::Plain([1.0, 1.0, 1.0, 1.0]),
            max_width: None,
            wrap: false,
            align: TextAlign::Left,
        }
    }
}

impl DrawableText {
    pub fn style_at(&self, now_ms: f64) -> TextStyle {
        TextStyle {
            text: self.text.clone(),
            font: self.font.clone(),
            color: self.color.value_at(now_ms),
            max_width: self.max_width,
            wrap: self.wrap,
            align: self.align,
        }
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
    pub fn placement(&self) -> &DrawablePlacement {
        match self {
            Self::Rect(rect) => &rect.placement,
            Self::Text(text) => &text.placement,
            Self::Image(image) => &image.placement,
            Self::Window(window) => &window.placement,
        }
    }

    pub fn placement_mut(&mut self) -> &mut DrawablePlacement {
        match self {
            Self::Rect(rect) => &mut rect.placement,
            Self::Text(text) => &mut text.placement,
            Self::Image(image) => &mut image.placement,
            Self::Window(window) => &mut window.placement,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Rect(_) => "rect",
            Self::Text(_) => "text",
            Self::Image(_) => "image",
            Self::Window(_) => "window",
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Rect(_) => "DrawableRect",
            Self::Text(_) => "DrawableText",
            Self::Image(_) => "DrawableImage",
            Self::Window(_) => "DrawableWindow",
        }
    }

    pub fn check(&self) -> Result<(), String> {
        let placement = self.placement();
        placement.check()?;
        if matches!(self, Self::Text(_)) && placement.vertical.start.is_some() && placement.vertical.end.is_some() {
            return Err("a text drawable is placed by top or bottom, not both".to_owned());
        }
        Ok(())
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
    use crate::core::animation::animated::Motion;

    fn plain(value: f64) -> Option<PlainOrAnimated<f64>> {
        Some(PlainOrAnimated::Plain(value))
    }

    #[test]
    fn each_axis_takes_any_two_of_start_end_and_length() {
        let parent = 100.0;
        let offsets = |start, end, length| AxisOffsets { start, end, length };
        assert_eq!(offsets(Some(10.0), Some(20.0), None).resolve(parent, 5.0), (10.0, 70.0));
        assert_eq!(offsets(Some(10.0), None, Some(30.0)).resolve(parent, 5.0), (10.0, 30.0));
        assert_eq!(offsets(None, Some(10.0), Some(30.0)).resolve(parent, 5.0), (60.0, 30.0));
        assert_eq!(offsets(Some(-2.0), Some(-2.0), None).resolve(parent, 5.0), (-2.0, 104.0));
        assert_eq!(offsets(None, Some(0.0), None).resolve(parent, 5.0), (95.0, 5.0));
        assert_eq!(offsets(Some(4.5), None, None).resolve(parent, 5.0), (4.5, 5.0));
        assert_eq!(offsets(None, None, Some(30.0)).resolve(parent, 5.0), (0.0, 30.0));
        assert_eq!(offsets(None, None, None).resolve(parent, 5.0), (0.0, 5.0));
        assert_eq!(offsets(Some(60.0), Some(60.0), None).resolve(parent, 5.0), (60.0, 0.0));
    }

    #[test]
    fn an_axis_with_all_three_set_is_refused() {
        let mut drawable = Drawable::Rect(DrawableRect::default());
        drawable.placement_mut().horizontal = AxisAnchors { start: plain(0.0), end: plain(0.0), length: None };
        drawable.check().unwrap();
        drawable.placement_mut().horizontal.length = plain(10.0);
        assert!(drawable.check().unwrap_err().contains("clear one with nil"));
    }

    #[test]
    fn a_border_anchored_outside_follows_the_drawn_box_mid_spring() {
        let mut drawable = DrawablePlacement::default();
        let outside = AxisAnchors { start: plain(-2.0), end: plain(-2.0), length: None };
        drawable.horizontal = outside.clone();
        drawable.vertical = outside;
        let drawn = Rectangle::<f64, Logical>::new((101.37, 52.5).into(), (640.81, 411.2).into());
        let area = drawable.area_at(0.0, drawn, Size::default());
        assert_eq!(area.loc, Point::from((99.37, 50.5)));
        assert!((area.size.w - 644.81).abs() < 1e-9 && (area.size.h - 415.2).abs() < 1e-9, "{area:?}");
    }

    #[test]
    fn text_sits_at_the_left_centre_or_right_of_its_box() {
        let drawable = DrawablePlacement {
            horizontal: AxisAnchors { start: None, end: plain(0.0), length: plain(24.0) },
            ..DrawablePlacement::default()
        };
        let parent = Rectangle::<f64, Logical>::new((100.0, 50.0).into(), (300.0, 200.0).into());
        let glyph = Size::from((9.0, 20.0));
        let x = |align| drawable.text_location_at(0.0, parent, glyph, align).x;
        assert_eq!(x(TextAlign::Left), 376.0);
        assert_eq!(x(TextAlign::Center), 383.5);
        assert_eq!(x(TextAlign::Right), 391.0);
    }

    #[test]
    fn text_is_placed_by_top_or_bottom_but_not_both() {
        let mut drawable = Drawable::Text(DrawableText::default());
        drawable.placement_mut().vertical = AxisAnchors { start: plain(0.0), end: plain(0.0), length: None };
        assert!(drawable.check().unwrap_err().contains("top or bottom"));
    }

    #[test]
    fn an_animated_offset_keeps_its_fractions_and_moves_from_where_it_was() {
        let tween = Animated::new(Motion::Tween {
            target: Value::number(100.0),
            duration_ms: 100.0,
            easing: crate::core::animation::easing::Easing::Linear,
            start: None,
        });
        let left = PlainOrAnimated::animated_from(Some(&PlainOrAnimated::Plain(0.0)), tween, 0.0, 1000.0);
        let anchors = AxisAnchors { start: Some(left), end: None, length: plain(10.0) };
        assert_eq!(anchors.offsets_at(1000.0).start, Some(0.0));
        assert!((anchors.offsets_at(1033.5).start.unwrap() - 33.5).abs() < 1e-9);
        assert_eq!(anchors.offsets_at(1100.0).start, Some(100.0));
        assert!(!anchors.settled(1050.0) && anchors.settled(1100.0));
    }

    #[test]
    fn a_drawn_area_is_only_given_while_visible() {
        let mut placement = DrawablePlacement::default();
        assert_eq!(placement.drawn_area(), None);
        let area = Rectangle::<f64, Logical>::new((10.5, 20.0).into(), (30.0, 40.25).into());
        placement.last_drawn_area.set(Some(area));
        assert_eq!(placement.drawn_area(), Some(area));
        placement.visible = false;
        assert_eq!(placement.drawn_area(), None);
    }

    #[test]
    fn an_animated_colour_rests_on_its_target() {
        let red = [1.0, 0.0, 0.0, 1.0];
        let tween = Animated::new(Motion::Tween {
            target: Value::color_from_srgba(red),
            duration_ms: 50.0,
            easing: crate::core::animation::easing::Easing::Linear,
            start: None,
        });
        let colour = PlainOrAnimated::animated_from(None, tween, [0.0, 0.0, 1.0, 1.0], 0.0);
        let [r, g, b, a] = colour.value_at(50.0);
        assert!((r - 1.0).abs() < 1e-4 && g.abs() < 1e-4 && b.abs() < 1e-4 && (a - 1.0).abs() < 1e-4);
    }
}
