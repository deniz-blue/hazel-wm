use smithay::wayland::shell::wlr_layer::Layer;

use super::{events::DrawableEvents, plain_or_animated::PlainOrAnimated};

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

#[derive(Clone, Debug)]
pub struct DrawablePlacement {
    pub horizontal: AxisAnchors,
    pub vertical: AxisAnchors,
    pub z: i32,
    pub layer: Option<Layer>,
    pub visible: bool,
    pub events: DrawableEvents,
}

impl Default for DrawablePlacement {
    fn default() -> Self {
        Self { horizontal: AxisAnchors::default(), vertical: AxisAnchors::default(), z: 0, layer: None, visible: true, events: DrawableEvents::default() }
    }
}

impl DrawablePlacement {
    pub fn layer_or_default(&self) -> Layer {
        self.layer.unwrap_or(Layer::Top)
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
    use crate::animation::{
        animated::{Animated, Motion},
        value::Value,
    };

    #[test]
    fn an_animated_offset_keeps_its_fractions_and_moves_from_where_it_was() {
        let tween =
            Animated::new(Motion::Tween { target: Value::number(100.0), duration_ms: 100.0, easing: crate::animation::easing::Easing::Linear, start: None });
        let left = PlainOrAnimated::animated_from(Some(&PlainOrAnimated::Plain(0.0)), tween, 0.0, 1000.0);
        let anchors = AxisAnchors { start: Some(left), end: None, length: Some(Plain(10.0)) };
        assert_eq!(anchors.offsets_at(1000.0).start, Some(0.0));
        assert!((anchors.offsets_at(1033.5).start.unwrap() - 33.5).abs() < 1e-9);
        assert_eq!(anchors.offsets_at(1100.0).start, Some(100.0));
        assert!(!anchors.settled(1050.0) && anchors.settled(1100.0));
    }
}
