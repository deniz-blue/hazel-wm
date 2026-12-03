use smithay::{
    utils::{Logical, Point, Rectangle, Size},
    wayland::shell::wlr_layer::Layer,
};

use super::{
    drawable_text::{TextAlignX, TextAlignY},
    plain_or_animated::PlainOrAnimated,
};

pub const MAXIMUM_SIZE: i32 = 16384;
pub const MAXIMUM_OFFSET: i32 = 16384;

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
        let offset =
            |anchor: &Option<PlainOrAnimated<f64>>| anchor.as_ref().map(|anchor| clamped_within(anchor.value_at(now_ms), -MAXIMUM_OFFSET, MAXIMUM_OFFSET));
        AxisOffsets {
            start: offset(&self.start),
            end: offset(&self.end),
            length: self.length.as_ref().map(|length| clamped_within(length.value_at(now_ms), 0, MAXIMUM_SIZE)),
        }
    }

    const fn all_set(&self) -> bool {
        self.start.is_some() && self.end.is_some() && self.length.is_some()
    }

    fn settled(&self, now_ms: f64) -> bool {
        [&self.start, &self.end, &self.length].iter().all(|anchor| anchor.as_ref().is_none_or(|anchor| anchor.settled(now_ms)))
    }
}

impl AxisOffsets {
    pub(super) fn fixed_length(&self, parent_length: f64) -> Option<f64> {
        match (self.start, self.end, self.length) {
            (Some(start), Some(end), _) => Some((parent_length - start - end).max(0.0)),
            (_, _, length) => length,
        }
    }

    fn resolve(&self, parent_length: f64, natural_length: f64) -> (f64, f64) {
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

#[derive(Clone, Debug)]
pub struct DrawablePlacement {
    pub horizontal: AxisAnchors,
    pub vertical: AxisAnchors,
    pub z: i32,
    pub layer: Option<Layer>,
    pub visible: bool,
}

impl Default for DrawablePlacement {
    fn default() -> Self {
        Self { horizontal: AxisAnchors::default(), vertical: AxisAnchors::default(), z: 0, layer: None, visible: true }
    }
}

impl DrawablePlacement {
    pub fn layer_or_default(&self) -> Layer {
        self.layer.unwrap_or(Layer::Top)
    }

    pub fn area_at(&self, now_ms: f64, parent: Rectangle<f64, Logical>, natural: Size<f64, Logical>) -> Rectangle<f64, Logical> {
        let (x, width) = self.horizontal.offsets_at(now_ms).resolve(parent.size.w, natural.w);
        let (y, height) = self.vertical.offsets_at(now_ms).resolve(parent.size.h, natural.h);
        Rectangle::new(parent.loc + Point::from((x, y)), Size::from((width, height)))
    }

    pub fn text_location_at(
        &self,
        now_ms: f64,
        parent: Rectangle<f64, Logical>,
        text_size: Size<f64, Logical>,
        align: (TextAlignX, TextAlignY),
    ) -> Point<f64, Logical> {
        let area = self.area_at(now_ms, parent, text_size);
        area.loc + Point::from((align.0.offset(area.size.w, text_size.w), align.1.offset(area.size.h, text_size.h)))
    }

    pub(super) fn check(&self) -> Result<(), String> {
        for (axis, [start, end, length]) in [(&self.horizontal, ["left", "right", "width"]), (&self.vertical, ["top", "bottom", "height"])] {
            if axis.all_set() {
                return Err(format!("{start}, {end} and {length} cannot all be set; clear one with nil"));
            }
        }
        Ok(())
    }

    pub(super) fn settled(&self, now_ms: f64) -> bool {
        self.horizontal.settled(now_ms) && self.vertical.settled(now_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::{PlainOrAnimated::Plain, *};
    use crate::core::animation::{
        animated::{Animated, Motion},
        value::Value,
    };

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
    fn a_border_anchored_outside_follows_the_drawn_box_mid_spring() {
        let mut drawable = DrawablePlacement::default();
        let outside = AxisAnchors { start: Some(Plain(-2.0)), end: Some(Plain(-2.0)), length: None };
        drawable.horizontal = outside.clone();
        drawable.vertical = outside;
        let drawn = Rectangle::<f64, Logical>::new((101.37, 52.5).into(), (640.81, 411.2).into());
        let area = drawable.area_at(0.0, drawn, Size::default());
        assert_eq!(area.loc, Point::from((99.37, 50.5)));
        assert!((area.size.w - 644.81).abs() < 1e-9 && (area.size.h - 415.2).abs() < 1e-9, "{area:?}");
    }

    #[test]
    fn text_sits_at_the_left_centre_or_right_and_top_centre_or_bottom_of_its_box() {
        let drawable = DrawablePlacement {
            horizontal: AxisAnchors { start: None, end: Some(Plain(0.0)), length: Some(Plain(24.0)) },
            vertical: AxisAnchors { start: Some(Plain(10.0)), end: None, length: Some(Plain(60.0)) },
            ..DrawablePlacement::default()
        };
        let parent = Rectangle::<f64, Logical>::new((100.0, 50.0).into(), (300.0, 200.0).into());
        let glyph = Size::from((9.0, 20.0));
        let at = |x, y| drawable.text_location_at(0.0, parent, glyph, (x, y));
        assert_eq!(at(TextAlignX::Left, TextAlignY::Top), Point::from((376.0, 60.0)));
        assert_eq!(at(TextAlignX::Center, TextAlignY::Center), Point::from((383.5, 80.0)));
        assert_eq!(at(TextAlignX::Right, TextAlignY::Bottom), Point::from((391.0, 100.0)));
        let natural_height = DrawablePlacement { vertical: AxisAnchors { start: Some(Plain(10.0)), end: None, length: None }, ..drawable };
        assert_eq!(natural_height.text_location_at(0.0, parent, glyph, (TextAlignX::Left, TextAlignY::Bottom)).y, 60.0);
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
        let anchors = AxisAnchors { start: Some(left), end: None, length: Some(Plain(10.0)) };
        assert_eq!(anchors.offsets_at(1000.0).start, Some(0.0));
        assert!((anchors.offsets_at(1033.5).start.unwrap() - 33.5).abs() < 1e-9);
        assert_eq!(anchors.offsets_at(1100.0).start, Some(100.0));
        assert!(!anchors.settled(1050.0) && anchors.settled(1100.0));
    }
}
