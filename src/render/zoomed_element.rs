use smithay::{
    backend::renderer::{
        Renderer,
        element::{Element, Id, Kind, RenderElement, UnderlyingStorage, utils::CropRenderElement},
        utils::{CommitCounter, DamageSet, OpaqueRegions},
    },
    utils::{Buffer, Physical, Point, Rectangle, Scale, Transform, user_data::UserDataMap},
};

use crate::render::elements::{HazelElement, HazelRenderer};

pub struct ZoomedElement<E> {
    element: E,
    zoom: f64,
}

fn zoomed_by_edges(rect: Rectangle<i32, Physical>, zoom: f64) -> Rectangle<i32, Physical> {
    let edge = |position: i32| (f64::from(position) * zoom).round() as i32;
    let (left, top) = (edge(rect.loc.x), edge(rect.loc.y));
    Rectangle::new((left, top).into(), (edge(rect.loc.x + rect.size.w) - left, edge(rect.loc.y + rect.size.h) - top).into())
}

impl<R: HazelRenderer> HazelElement<R> {
    pub fn cropped_to(self, scale: Scale<f64>, crop: Rectangle<i32, Physical>) -> Option<Self> {
        match self {
            Self::Memory(element) => CropRenderElement::from_element(element, scale, crop).map(Self::CroppedMemory),
            Self::Solid(element) => CropRenderElement::from_element(element, scale, crop).map(Self::CroppedSolid),
            other => Some(other),
        }
    }

    pub fn zoomed_from_screen_corner(self, zoom: f64) -> Self {
        if (zoom - 1.0).abs() < f64::EPSILON {
            return self;
        }
        match self {
            Self::Memory(element) => Self::ZoomedMemory(ZoomedElement { element, zoom }),
            Self::Solid(element) => Self::ZoomedSolid(ZoomedElement { element, zoom }),
            Self::CroppedMemory(element) => Self::ZoomedCroppedMemory(ZoomedElement { element, zoom }),
            Self::CroppedSolid(element) => Self::ZoomedCroppedSolid(ZoomedElement { element, zoom }),
            Self::PictureSurface(element) => Self::ZoomedPictureSurface(ZoomedElement { element, zoom }),
            Self::PicturePopup(element) => Self::ZoomedPicturePopup(ZoomedElement { element, zoom }),
            Self::PictureSnapshot(element) => Self::ZoomedPictureSnapshot(ZoomedElement { element, zoom }),
            other => other,
        }
    }
}

impl<E: Element> Element for ZoomedElement<E> {
    fn id(&self) -> &Id {
        self.element.id()
    }

    fn current_commit(&self) -> CommitCounter {
        self.element.current_commit()
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        self.element.src()
    }

    fn transform(&self) -> Transform {
        self.element.transform()
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        zoomed_by_edges(self.element.geometry(scale), self.zoom)
    }

    fn damage_since(&self, scale: Scale<f64>, commit: Option<CommitCounter>) -> DamageSet<i32, Physical> {
        let damage = self.element.damage_since(scale, commit).into_iter();
        damage.map(|rect| rect.to_f64().upscale(self.zoom).to_i32_up()).collect()
    }

    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        let corner: Point<i32, Physical> = self.element.geometry(scale).loc;
        let zoomed_corner = self.geometry(scale).loc;
        let within_element = |region: Rectangle<i32, Physical>| {
            let zoomed = zoomed_by_edges(Rectangle::new(region.loc + corner, region.size), self.zoom);
            Rectangle::new(zoomed.loc - zoomed_corner, zoomed.size)
        };
        self.element.opaque_regions(scale).into_iter().map(within_element).collect()
    }

    fn alpha(&self) -> f32 {
        self.element.alpha()
    }

    fn kind(&self) -> Kind {
        self.element.kind()
    }

    fn is_framebuffer_effect(&self) -> bool {
        self.element.is_framebuffer_effect()
    }
}

impl<R: Renderer, E: RenderElement<R>> RenderElement<R> for ZoomedElement<E> {
    fn draw(
        &self,
        frame: &mut R::Frame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&UserDataMap>,
    ) -> Result<(), R::Error> {
        self.element.draw(frame, src, dst, damage, opaque_regions, cache)
    }

    fn underlying_storage(&self, renderer: &mut R) -> Option<UnderlyingStorage<'_>> {
        self.element.underlying_storage(renderer)
    }

    fn capture_framebuffer(
        &self,
        frame: &mut R::Frame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        cache: &UserDataMap,
    ) -> Result<(), R::Error> {
        self.element.capture_framebuffer(frame, src, dst, cache)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_that_touch_still_touch_after_zooming() {
        let (left, right) = (Rectangle::new((0, 0).into(), (7, 3).into()), Rectangle::new((7, 0).into(), (5, 3).into()));
        for zoom in [0.3, 0.37, 1.7] {
            let (left, right) = (zoomed_by_edges(left, zoom), zoomed_by_edges(right, zoom));
            assert_eq!(left.loc.x + left.size.w, right.loc.x, "{zoom}");
        }
    }
}
