use smithay::utils::{Logical, Point, Rectangle, Size};

use crate::core::animation::oklab::{oklab_to_srgb, srgb_to_oklab};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValueKind {
    Number,
    Point,
    Size,
    Rect,
    Color,
    Insets,
}

impl ValueKind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Point => "Point",
            Self::Size => "Size",
            Self::Rect => "Rect",
            Self::Color => "Color",
            Self::Insets => "Insets",
        }
    }

    const fn component_count(self) -> usize {
        match self {
            Self::Number => 1,
            Self::Point | Self::Size => 2,
            Self::Rect | Self::Color | Self::Insets => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RectPart {
    Position,
    Size,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value {
    pub kind: ValueKind,
    pub components: [f64; 4],
}

impl Value {
    pub const fn zero(kind: ValueKind) -> Self {
        Self { kind, components: [0.0; 4] }
    }

    pub const fn number(number: f64) -> Self {
        Self { kind: ValueKind::Number, components: [number, 0.0, 0.0, 0.0] }
    }

    pub const fn point(point: Point<f64, Logical>) -> Self {
        Self { kind: ValueKind::Point, components: [point.x, point.y, 0.0, 0.0] }
    }

    pub const fn size(size: Size<f64, Logical>) -> Self {
        Self { kind: ValueKind::Size, components: [size.w, size.h, 0.0, 0.0] }
    }

    pub const fn rect(rect: Rectangle<f64, Logical>) -> Self {
        Self { kind: ValueKind::Rect, components: [rect.loc.x, rect.loc.y, rect.size.w, rect.size.h] }
    }

    pub const fn rect_of(position: &Value, size: &Value) -> Self {
        let ([x, y, ..], [width, height, ..]) = (position.components, size.components);
        Self { kind: ValueKind::Rect, components: [x, y, width, height] }
    }

    pub const fn part_of_rect(&self, part: RectPart) -> Value {
        let [x, y, width, height] = self.components;
        match part {
            RectPart::Position => Self { kind: ValueKind::Point, components: [x, y, 0.0, 0.0] },
            RectPart::Size => Self { kind: ValueKind::Size, components: [width, height, 0.0, 0.0] },
        }
    }

    pub const fn insets(sides: [f64; 4]) -> Self {
        Self { kind: ValueKind::Insets, components: sides }
    }

    pub fn color_from_srgba(srgba: [f32; 4]) -> Self {
        Self::color(srgba.map(f64::from))
    }

    pub fn color([red, green, blue, alpha]: [f64; 4]) -> Self {
        let [l, a, b] = srgb_to_oklab([red, green, blue]);
        Self { kind: ValueKind::Color, components: [l, a, b, alpha] }
    }

    pub const fn as_number(&self) -> f64 {
        self.components[0]
    }

    pub const fn as_point(&self) -> Point<f64, Logical> {
        Point::new(self.components[0], self.components[1])
    }

    pub fn as_size(&self) -> Size<f64, Logical> {
        Size::new(self.components[0].max(0.0), self.components[1].max(0.0))
    }

    pub fn as_rect(&self) -> Rectangle<f64, Logical> {
        let [x, y, width, height] = self.components;
        Rectangle::new(Point::new(x, y), Size::new(width.max(0.0), height.max(0.0)))
    }

    pub fn as_srgba(&self) -> [f32; 4] {
        self.as_color().map(|channel| channel as f32)
    }

    pub fn as_color(&self) -> [f64; 4] {
        let [l, a, b, alpha] = self.components;
        let [red, green, blue] = oklab_to_srgb([l, a, b]);
        [red, green, blue, alpha.clamp(0.0, 1.0)]
    }

    pub fn map(&self, other: &Value, combine: impl Fn(f64, f64) -> f64) -> Value {
        let mut components = [0.0; 4];
        for (index, slot) in components.iter_mut().enumerate().take(self.kind.component_count()) {
            *slot = combine(self.components[index], other.components[index]);
        }
        Value { kind: self.kind, components }
    }

    pub fn lerp(&self, other: &Value, amount: f64) -> Value {
        self.map(other, |from, to| from + (to - from) * amount)
    }

    pub fn largest_component(&self) -> f64 {
        self.components[..self.kind.component_count()].iter().fold(0.0, |largest, component| largest.max(component.abs()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halfway_between_red_and_blue_is_not_the_muddy_srgb_average() {
        let red = Value::color_from_srgba([1.0, 0.0, 0.0, 1.0]);
        let blue = Value::color_from_srgba([0.0, 0.0, 1.0, 1.0]);
        let [r, g, b, a] = red.lerp(&blue, 0.5).as_srgba();
        assert!(r > 0.5 && b > 0.5, "OKLab keeps the middle bright, got {r} {g} {b}");
        assert_eq!(a, 1.0);
    }

    #[test]
    fn lerp_only_touches_the_components_of_its_kind() {
        let from = Value::point(Point::new(0.0, 10.0));
        let to = Value::point(Point::new(100.0, 20.0));
        assert_eq!(from.lerp(&to, 0.25).components, [25.0, 12.5, 0.0, 0.0]);
    }
}
