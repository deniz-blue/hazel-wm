use smithay::{
    backend::renderer::utils::RendererSurfaceStateUserData,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Physical, Point, Rectangle, Scale, Size},
    wayland::{
        background_effect::BackgroundEffectSurfaceCachedState,
        compositor::{RectangleKind, RegionAttributes, SurfaceData, TraversalAction, with_surface_tree_downward},
    },
};

use super::BlurRequest;

fn blur_region_rects(region: &RegionAttributes, surface: Rectangle<i32, Logical>) -> Vec<Rectangle<i32, Logical>> {
    region.rects.iter().fold(vec![], |mut rects, (kind, rect)| match kind {
        RectangleKind::Add => {
            let added = rect.intersection(surface).map(|rect| Rectangle::subtract_rects_many([rect], rects.iter().copied())).unwrap_or_default();
            rects.extend(added);
            rects
        }
        RectangleKind::Subtract => Rectangle::subtract_rects_many(rects, [*rect]),
    })
}

fn surface_offset(states: &SurfaceData) -> Option<(Point<i32, Logical>, Size<i32, Logical>)> {
    let state = states.data_map.get::<RendererSurfaceStateUserData>()?.lock().ok()?;
    state.view().map(|view| (view.offset, view.dst))
}

fn rounded(area: Rectangle<f64, Physical>) -> Rectangle<i32, Physical> {
    let start = area.loc.to_i32_round();
    let end = (area.loc + area.size).to_i32_round::<i32>();
    Rectangle::new(start, (end.x - start.x, end.y - start.y).into())
}

fn with_whole(asked: Vec<Rectangle<i32, Physical>>, whole: Rectangle<i32, Physical>) -> Vec<Rectangle<i32, Physical>> {
    let mut regions = Rectangle::subtract_rects_many(asked, [whole]);
    regions.push(whole);
    regions
}

impl BlurRequest<'_> {
    pub(super) fn regions(&self) -> Vec<Rectangle<i32, Physical>> {
        let asked = self.placement.blur_regions(self.surface);
        let mut regions = match self.behind {
            Some(behind) => with_whole(asked, self.placement.area(behind)),
            None => asked,
        };
        regions.retain(|region| !region.is_empty());
        regions
    }
}

pub struct SurfaceTreePlacement {
    pub location: Point<i32, Physical>,
    pub stretch: Option<(Point<i32, Physical>, Scale<f64>)>,
    pub scale: Scale<f64>,
}

impl SurfaceTreePlacement {
    fn place(&self, area: Rectangle<f64, Physical>) -> Rectangle<i32, Physical> {
        let Some((origin, stretch)) = self.stretch else {
            return rounded(area);
        };
        let origin = origin.to_f64();
        let loc = Point::from(((area.loc.x - origin.x) * stretch.x + origin.x, (area.loc.y - origin.y) * stretch.y + origin.y));
        rounded(Rectangle::new(loc, (area.size.w * stretch.x, area.size.h * stretch.y).into()))
    }

    fn area(&self, rect: Rectangle<i32, Logical>) -> Rectangle<i32, Physical> {
        self.place(Rectangle::new(self.location.to_f64() + rect.loc.to_f64().to_physical(self.scale), rect.size.to_f64().to_physical(self.scale)))
    }

    fn blur_regions(&self, surface: &WlSurface) -> Vec<Rectangle<i32, Physical>> {
        let mut regions = vec![];
        let scale = self.scale;
        with_surface_tree_downward(
            surface,
            self.location.to_f64(),
            |_, states, location| match surface_offset(states) {
                Some((offset, _)) => TraversalAction::DoChildren(*location + offset.to_f64().to_physical(scale)),
                None => TraversalAction::SkipChildren,
            },
            |_, states, location| {
                let Some((offset, size)) = surface_offset(states) else { return };
                let Some(region) = states.cached_state.get::<BackgroundEffectSurfaceCachedState>().current().blur_region.clone() else { return };
                let location = *location + offset.to_f64().to_physical(scale);
                for rect in blur_region_rects(&region, Rectangle::from_size(size)) {
                    let area = Rectangle::new(location + rect.loc.to_f64().to_physical(scale), rect.size.to_f64().to_physical(scale));
                    regions.push(self.place(area));
                }
            },
            |_, _, _| true,
        );
        regions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blur_region_adds_and_subtracts_in_order_and_stays_inside_the_surface() {
        let rect = |x, y, w, h| Rectangle::<i32, Logical>::new((x, y).into(), (w, h).into());
        let region = RegionAttributes {
            rects: vec![
                (RectangleKind::Add, rect(-50, -50, 1000, 1000)),
                (RectangleKind::Subtract, rect(0, 0, 100, 20)),
                (RectangleKind::Add, rect(10, 0, 20, 10)),
            ],
        };
        let rects = blur_region_rects(&region, rect(0, 0, 200, 100));
        let area: i32 = rects.iter().map(|rect| rect.size.w * rect.size.h).sum();
        assert_eq!(area, 200 * 100 - 100 * 20 + 20 * 10);
        let inside = |x, y| rects.iter().any(|rect| rect.contains((x, y)));
        assert!(inside(15, 5) && !inside(50, 5) && inside(150, 5) && inside(50, 50) && !inside(250, 50));
        for (index, a) in rects.iter().enumerate() {
            assert!(rects[index + 1..].iter().all(|b| !a.overlaps(*b)), "{rects:?} overlap");
        }
    }

    #[test]
    fn a_blur_behind_the_whole_window_covers_it_once_and_keeps_what_the_app_asked_for_outside_it() {
        let rect = |x, y, w, h| Rectangle::<i32, Physical>::new((x, y).into(), (w, h).into());
        let regions = with_whole(vec![rect(0, 0, 50, 50), rect(180, 0, 40, 20)], rect(10, 10, 200, 100));
        let area: i32 = regions.iter().map(|rect| rect.size.w * rect.size.h).sum();
        assert_eq!(area, 200 * 100 + (50 * 50 - 40 * 40) + (40 * 20 - 30 * 10));
        for (index, a) in regions.iter().enumerate() {
            assert!(regions[index + 1..].iter().all(|b| !a.overlaps(*b)), "{regions:?} overlap");
        }
    }

    #[test]
    fn the_whole_window_lands_where_its_surface_is_drawn_and_stretched() {
        let placement = SurfaceTreePlacement { location: (100, 50).into(), stretch: Some(((100, 50).into(), Scale::from(0.5))), scale: Scale::from(2.0) };
        let whole = placement.area(Rectangle::new((10, 10).into(), (200, 100).into()));
        assert_eq!(whole, Rectangle::new((110, 60).into(), (200, 100).into()));
    }
}
