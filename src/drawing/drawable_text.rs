use smithay::utils::{Logical, Point};

use super::{
    align::{Align, LineAlign, START},
    fonts::FontSpec,
    pixels::Color,
    placement::DrawablePlacement,
    plain_or_animated::PlainOrAnimated,
    text::TextWidthLimit,
};

pub const MAXIMUM_FONT_SIZE: f32 = 1024.0;

#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    pub text: String,
    pub font: FontSpec,
    pub color: Color,
    pub box_width: Option<i32>,
    pub wrap: bool,
    pub line_align: LineAlign,
}

impl TextStyle {
    pub const fn width_limit(&self) -> TextWidthLimit {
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
    pub align: Align,
}

impl Default for DrawableText {
    fn default() -> Self {
        Self {
            placement: DrawablePlacement::default(),
            text: String::new(),
            font: FontSpec::default(),
            color: PlainOrAnimated::Plain([1.0, 1.0, 1.0, 1.0]),
            wrap: false,
            align: PlainOrAnimated::Plain(START),
        }
    }
}

impl DrawableText {
    pub fn style_at(&self, now_ms: f64, box_width: Option<i32>) -> TextStyle {
        TextStyle {
            text: self.text.clone(),
            font: self.font.clone(),
            color: self.color.value_at(now_ms),
            box_width,
            wrap: self.wrap,
            line_align: LineAlign::nearest_to(self.align.value_at(now_ms).x),
        }
    }

    pub fn align_at(&self, now_ms: f64) -> Point<f64, Logical> {
        self.align.value_at(now_ms)
    }
}
