use taffy::{
    Dimension, Display, FlexDirection, LengthPercentage, LengthPercentageAuto, Position, Rect, Size, Style,
    style_helpers::{auto, length},
};

use crate::drawing::{container::Flow, drawable::Drawable, placement::AxisOffsets};

fn inset(anchor: Option<f64>) -> LengthPercentageAuto {
    anchor.map_or_else(auto, |anchor| length(anchor as f32))
}

fn dimension(length_of: Option<f64>) -> Dimension {
    length_of.map_or_else(auto, |value| length(value as f32))
}

pub struct Offsets {
    pub across: AxisOffsets,
    pub down: AxisOffsets,
}

impl Offsets {
    pub fn of(drawable: &Drawable, now_ms: f64) -> Self {
        let placement = drawable.placement();
        Self { across: placement.horizontal.offsets_at(now_ms), down: placement.vertical.offsets_at(now_ms) }
    }

    pub const fn is_anchored(&self) -> bool {
        self.across.start.is_some() || self.across.end.is_some() || self.down.start.is_some() || self.down.end.is_some()
    }

    pub const fn width_from_above(&self, stretched: bool) -> bool {
        self.across.length.is_some() || (self.across.start.is_some() && self.across.end.is_some()) || stretched
    }

    pub const fn height_from_above(&self, stretched: bool) -> bool {
        self.down.length.is_some() || (self.down.start.is_some() && self.down.end.is_some()) || stretched
    }
}

pub fn child_style(offsets: &Offsets, flows: bool) -> Style {
    Style {
        position: if flows { Position::Relative } else { Position::Absolute },
        inset: Rect { left: inset(offsets.across.start), right: inset(offsets.across.end), top: inset(offsets.down.start), bottom: inset(offsets.down.end) },
        size: Size { width: dimension(offsets.across.length), height: dimension(offsets.down.length) },
        flex_shrink: 0.0,
        flex_grow: 0.0,
        ..Style::default()
    }
}

pub fn container_style(base: &Style, flow: Option<Flow>, gap: f64, padding: [f64; 4]) -> Style {
    let side = |value: f64| -> LengthPercentage { length(value.max(0.0) as f32) };
    let [top, right, bottom, left] = padding;
    Style {
        display: Display::Flex,
        flex_direction: if flow == Some(Flow::Column) { FlexDirection::Column } else { FlexDirection::Row },
        gap: Size { width: side(gap), height: side(gap) },
        padding: Rect { left: side(left), right: side(right), top: side(top), bottom: side(bottom) },
        ..base.clone()
    }
}

pub fn root_style(size: Size<f32>) -> Style {
    Style { display: Display::Flex, position: Position::Relative, size: Size { width: length(size.width), height: length(size.height) }, ..Style::default() }
}
