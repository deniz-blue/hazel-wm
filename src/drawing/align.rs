use smithay::utils::{Logical, Point, Size};

use super::plain_or_animated::PlainOrAnimated;

pub type Align = PlainOrAnimated<Point<f64, Logical>>;

pub const START: Point<f64, Logical> = Point::new(0.0, 0.0);
pub const CENTRE: Point<f64, Logical> = Point::new(0.5, 0.5);

pub fn offset_in_leftover(align: Point<f64, Logical>, leftover: Size<f64, Logical>) -> Point<f64, Logical> {
    Point::from((align.x * leftover.w, align.y * leftover.h))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl LineAlign {
    pub fn nearest_to(fraction: f64) -> Self {
        match fraction {
            fraction if fraction < 0.25 => Self::Left,
            fraction if fraction > 0.75 => Self::Right,
            _ => Self::Center,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fraction_of_the_leftover_space_is_the_offset() {
        let leftover = Size::from((10.0, 20.0));
        assert_eq!(offset_in_leftover(START, leftover), Point::from((0.0, 0.0)));
        assert_eq!(offset_in_leftover(CENTRE, leftover), Point::from((5.0, 10.0)));
        assert_eq!(offset_in_leftover(Point::from((1.0, 0.25)), leftover), Point::from((10.0, 5.0)));
    }

    #[test]
    fn lines_of_wrapped_text_sit_at_the_nearest_of_left_centre_and_right() {
        assert_eq!(
            [0.0, 0.2, 0.5, 0.7, 1.0].map(LineAlign::nearest_to),
            [LineAlign::Left, LineAlign::Left, LineAlign::Center, LineAlign::Center, LineAlign::Right]
        );
    }
}
