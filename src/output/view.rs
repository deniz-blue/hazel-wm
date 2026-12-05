use smithay::utils::{Logical, Point, Rectangle, Size};

const ROUNDING_ERROR: f64 = 1e-6;
const SMALLEST_SIDE: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutputView {
    pub area: Rectangle<f64, Logical>,
    pub screen_size: Size<i32, Logical>,
}

impl OutputView {
    pub fn new(area: Rectangle<f64, Logical>, screen_size: Size<i32, Logical>) -> Self {
        let screen = screen_size.to_f64();
        let unzoomed = (area.size.w - screen.w).abs() < ROUNDING_ERROR && (area.size.h - screen.h).abs() < ROUNDING_ERROR;
        let area = if unzoomed {
            Rectangle::new(area.loc.to_i32_round::<i32>().to_f64(), screen)
        } else {
            Rectangle::new(area.loc, (area.size.w.max(SMALLEST_SIDE), area.size.h.max(SMALLEST_SIDE)).into())
        };
        Self { area, screen_size }
    }

    pub fn zoom(&self) -> f64 {
        f64::from(self.screen_size.w) / self.area.size.w
    }

    pub fn screen_point_of(&self, canvas_point: Point<f64, Logical>) -> Point<f64, Logical> {
        (canvas_point - self.area.loc).upscale(self.zoom())
    }

    pub fn canvas_point_at(&self, screen_point: Point<f64, Logical>) -> Point<f64, Logical> {
        self.area.loc + screen_point.downscale(self.zoom())
    }

    pub fn screen_rect_of(&self, canvas_rect: Rectangle<f64, Logical>) -> Rectangle<f64, Logical> {
        Rectangle::new(self.screen_point_of(canvas_rect.loc), canvas_rect.size.upscale(self.zoom()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(area: (f64, f64, f64, f64)) -> OutputView {
        OutputView::new(Rectangle::new((area.0, area.1).into(), (area.2, area.3).into()), (800, 600).into())
    }

    #[test]
    fn a_screen_point_maps_through_a_zoomed_out_area() {
        let view = view((100.0, 50.0, 1600.0, 1200.0));
        assert_eq!(view.zoom(), 0.5);
        assert_eq!(view.canvas_point_at((400.0, 300.0).into()), (900.0, 650.0).into());
        assert_eq!(view.screen_point_of((900.0, 650.0).into()), (400.0, 300.0).into());
        let window = Rectangle::new((300.0, 250.0).into(), (200.0, 100.0).into());
        assert_eq!(view.screen_rect_of(window), Rectangle::new((100.0, 100.0).into(), (100.0, 50.0).into()));
    }

    #[test]
    fn only_an_unzoomed_area_sits_on_whole_units() {
        assert_eq!(view((10.4, 0.6, 800.0, 600.0)).area.loc, (10.0, 1.0).into());
        assert_eq!(view((10.4, 0.6, 400.0, 300.0)).area.loc, (10.4, 0.6).into());
    }

    #[test]
    fn an_area_that_has_shrunk_to_nothing_still_has_a_finite_zoom() {
        assert!(view((0.0, 0.0, 0.0, 0.0)).zoom().is_finite());
    }
}
