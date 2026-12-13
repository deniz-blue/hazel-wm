use smithay::utils::{Logical, Point, Rectangle, Size};

use super::align::offset_in_leftover;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageFit {
    #[default]
    Stretch,
    Contain,
    Cover,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FittedImage {
    pub source: Rectangle<f64, Logical>,
    pub destination: Rectangle<f64, Logical>,
}

pub fn fit_image(fit: ImageFit, image: Size<f64, Logical>, area: Rectangle<f64, Logical>, align: Point<f64, Logical>) -> FittedImage {
    let whole = Rectangle::from_size(image);
    if image.w <= 0.0 || image.h <= 0.0 || area.size.w <= 0.0 || area.size.h <= 0.0 {
        return FittedImage { source: whole, destination: Rectangle::new(area.loc, Size::default()) };
    }
    let (across, down) = (area.size.w / image.w, area.size.h / image.h);
    match fit {
        ImageFit::Stretch => FittedImage { source: whole, destination: area },
        ImageFit::Contain => {
            let scale = across.min(down);
            let size = Size::from((image.w * scale, image.h * scale));
            let loc = area.loc + offset_in_leftover(align, Size::from((area.size.w - size.w, area.size.h - size.h)));
            FittedImage { source: whole, destination: Rectangle::new(loc, size) }
        }
        ImageFit::Cover => {
            let scale = across.max(down);
            let shown = Size::from((area.size.w / scale, area.size.h / scale));
            let loc = Point::from(((image.w - shown.w) / 2.0, (image.h - shown.h) / 2.0));
            FittedImage { source: Rectangle::new(loc, shown), destination: area }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::align::CENTRE;

    fn area(x: f64, y: f64, w: f64, h: f64) -> Rectangle<f64, Logical> {
        Rectangle::new(Point::from((x, y)), Size::from((w, h)))
    }

    #[test]
    fn stretch_fills_the_area_with_the_whole_image() {
        let fitted = fit_image(ImageFit::Stretch, Size::from((200.0, 100.0)), area(10.0, 20.0, 50.0, 50.0), CENTRE);
        assert_eq!(fitted, FittedImage { source: area(0.0, 0.0, 200.0, 100.0), destination: area(10.0, 20.0, 50.0, 50.0) });
    }

    #[test]
    fn contain_shows_the_whole_image_centred_inside_the_area() {
        let fitted = fit_image(ImageFit::Contain, Size::from((200.0, 100.0)), area(10.0, 20.0, 100.0, 100.0), CENTRE);
        assert_eq!(fitted, FittedImage { source: area(0.0, 0.0, 200.0, 100.0), destination: area(10.0, 45.0, 100.0, 50.0) });
    }

    #[test]
    fn contain_sits_where_the_align_says_in_the_leftover_space() {
        let sit = |x, y| fit_image(ImageFit::Contain, Size::from((200.0, 100.0)), area(10.0, 20.0, 100.0, 100.0), Point::from((x, y))).destination;
        assert_eq!(sit(0.0, 0.0), area(10.0, 20.0, 100.0, 50.0));
        assert_eq!(sit(1.0, 1.0), area(10.0, 70.0, 100.0, 50.0));
    }

    #[test]
    fn cover_fills_the_area_with_the_centre_of_the_image() {
        let fitted = fit_image(ImageFit::Cover, Size::from((200.0, 100.0)), area(10.0, 20.0, 100.0, 100.0), CENTRE);
        assert_eq!(fitted, FittedImage { source: area(50.0, 0.0, 100.0, 100.0), destination: area(10.0, 20.0, 100.0, 100.0) });
    }

    #[test]
    fn an_empty_area_draws_nothing() {
        for fit in [ImageFit::Stretch, ImageFit::Contain, ImageFit::Cover] {
            assert!(fit_image(fit, Size::from((20.0, 10.0)), area(0.0, 0.0, 0.0, 30.0), CENTRE).destination.is_empty());
        }
    }
}
