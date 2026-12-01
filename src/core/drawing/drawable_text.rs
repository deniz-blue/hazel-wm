use super::{
    pixels::Color,
    placement::DrawablePlacement,
    plain_or_animated::PlainOrAnimated,
    text::{FontSpec, TextWidthLimit},
};

pub const MAXIMUM_FONT_SIZE: f32 = 1024.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlignX {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlignX {
    pub(super) fn offset(self, box_width: f64, text_width: f64) -> f64 {
        match self {
            Self::Left => 0.0,
            Self::Center => (box_width - text_width) / 2.0,
            Self::Right => box_width - text_width,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlignY {
    #[default]
    Top,
    Center,
    Bottom,
}

impl TextAlignY {
    pub(super) fn offset(self, box_height: f64, text_height: f64) -> f64 {
        match self {
            Self::Top => 0.0,
            Self::Center => (box_height - text_height) / 2.0,
            Self::Bottom => box_height - text_height,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    pub text: String,
    pub font: FontSpec,
    pub color: Color,
    pub box_width: Option<i32>,
    pub wrap: bool,
    pub align_x: TextAlignX,
    pub align_y: TextAlignY,
}

impl TextStyle {
    pub fn width_limit(&self) -> TextWidthLimit {
        match self.box_width {
            None => TextWidthLimit::None,
            Some(width) if self.wrap => TextWidthLimit::WrapLines(width as f32),
            Some(width) => TextWidthLimit::CutWithEllipsis(width as f32),
        }
    }
}

#[derive(Clone, Debug)]
pub struct DrawableText {
    pub placement: DrawablePlacement,
    pub text: String,
    pub font: FontSpec,
    pub color: PlainOrAnimated<Color>,
    pub wrap: bool,
    pub align_x: TextAlignX,
    pub align_y: TextAlignY,
}

impl Default for DrawableText {
    fn default() -> Self {
        Self {
            placement: DrawablePlacement::default(),
            text: String::new(),
            font: FontSpec::default(),
            color: PlainOrAnimated::Plain([1.0, 1.0, 1.0, 1.0]),
            wrap: false,
            align_x: TextAlignX::Left,
            align_y: TextAlignY::Top,
        }
    }
}

impl DrawableText {
    pub fn style_at(&self, now_ms: f64, parent_width: f64) -> TextStyle {
        TextStyle {
            text: self.text.clone(),
            font: self.font.clone(),
            color: self.color.value_at(now_ms),
            box_width: self.placement.horizontal.offsets_at(now_ms).fixed_length(parent_width).map(|width| width.round() as i32),
            wrap: self.wrap,
            align_x: self.align_x,
            align_y: self.align_y,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::drawing::{placement::AxisAnchors, plain_or_animated::PlainOrAnimated::Plain};

    #[test]
    fn text_is_cut_or_wrapped_to_its_box_width_when_the_box_has_one() {
        let mut text = DrawableText::default();
        assert_eq!(text.style_at(0.0, 300.0).box_width, None);
        text.placement.horizontal = AxisAnchors { start: Some(Plain(10.0)), end: Some(Plain(20.0)), length: None };
        assert_eq!(text.style_at(0.0, 300.0).box_width, Some(270));
        text.placement.horizontal = AxisAnchors { start: None, end: Some(Plain(0.0)), length: Some(Plain(120.4)) };
        assert_eq!(text.style_at(0.0, 300.0).box_width, Some(120));
        text.wrap = true;
        assert_eq!(text.style_at(0.0, 300.0).width_limit(), TextWidthLimit::WrapLines(120.0));
    }
}
