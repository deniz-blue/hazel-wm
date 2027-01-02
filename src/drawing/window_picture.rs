use std::{any::Any, cell::RefCell, collections::HashMap, fmt, rc::Rc};

use smithay::{
    backend::renderer::{
        Renderer, RendererSuper,
        element::{
            Element, Id, Kind, RenderElement, UnderlyingStorage,
            surface::render_elements_from_surface_tree,
            utils::{CropRenderElement, RescaleRenderElement},
        },
        utils::{CommitCounter, DamageSet, OpaqueRegions},
    },
    desktop::Window,
    utils::{Buffer, Logical, Physical, Point, Rectangle, Scale, Size, Transform, user_data::UserDataMap},
    wayland::seat::WaylandFocus,
};

use super::{
    align::{Align, CENTRE},
    elements::DrawableParentArea,
    image_fit::{ImageFit, fit_image},
    listing::ListedDrawable,
    placement::DrawablePlacement,
    plain_or_animated::PlainOrAnimated,
};
use crate::{
    compositor::state::HazelCompositor,
    render::elements::{HazelElement, HazelRenderer},
    window::{closing::WindowSnapshot, rendering::popup_elements, weak_window_ref::WeakWindowRef},
};

#[derive(Clone)]
pub struct ClosedWindowFrame {
    pub geometry: Rectangle<i32, Logical>,
    pub snapshot: Rc<dyn Any>,
}

impl fmt::Debug for ClosedWindowFrame {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "ClosedWindowFrame({}x{})", self.geometry.size.w, self.geometry.size.h)
    }
}

#[derive(Clone, Debug)]
pub struct DrawableWindow {
    pub placement: DrawablePlacement,
    window: Option<WeakWindowRef>,
    pub popups: bool,
    pub fit: ImageFit,
    pub align: Align,
    pub closed_frame: Option<ClosedWindowFrame>,
}

impl DrawableWindow {
    pub fn new(window: Option<WeakWindowRef>) -> Self {
        Self {
            placement: DrawablePlacement::default(),
            window,
            popups: false,
            fit: ImageFit::Stretch,
            align: PlainOrAnimated::Plain(CENTRE),
            closed_frame: None,
        }
    }

    pub fn live_window(&self) -> Option<Window> {
        self.window.as_ref()?.upgrade().filter(smithay::utils::IsAlive::alive)
    }

    pub fn natural_size(&self) -> Size<f64, Logical> {
        let geometry = match (self.live_window(), &self.closed_frame) {
            (Some(window), _) => window.geometry(),
            (None, Some(frame)) => frame.geometry,
            (None, None) => return Size::default(),
        };
        geometry.size.to_f64()
    }

    pub fn show_window(&mut self, window: Option<WeakWindowRef>) {
        self.window = window;
        self.closed_frame = None;
    }

    pub fn window_closed(&mut self, closed: &Window, frame: Option<ClosedWindowFrame>) {
        if self.window.as_ref().is_some_and(|shown| shown.refers_to(closed)) {
            self.window = None;
            self.closed_frame = frame;
        }
    }
}

#[derive(Default)]
pub struct PictureElementIds(RefCell<HashMap<Id, Id>>);

impl PictureElementIds {
    fn renamer(&self) -> impl FnMut(&Id) -> Id + '_ {
        let previous = std::mem::take(&mut *self.0.borrow_mut());
        move |original: &Id| {
            let id = previous.get(original).cloned().unwrap_or_else(Id::new);
            self.0.borrow_mut().insert(original.clone(), id.clone());
            id
        }
    }
}

pub struct PictureElement<E> {
    element: E,
    id: Id,
}

impl<E: Element> PictureElement<E> {
    fn renamed(element: E, rename: &mut impl FnMut(&Id) -> Id) -> Self {
        let id = rename(element.id());
        Self { element, id }
    }
}

impl<E: Element> Element for PictureElement<E> {
    fn id(&self) -> &Id {
        &self.id
    }

    fn current_commit(&self) -> CommitCounter {
        self.element.current_commit()
    }

    fn location(&self, scale: Scale<f64>) -> Point<i32, Physical> {
        self.element.location(scale)
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        self.element.src()
    }

    fn transform(&self) -> Transform {
        self.element.transform()
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.element.geometry(scale)
    }

    fn damage_since(&self, scale: Scale<f64>, commit: Option<CommitCounter>) -> DamageSet<i32, Physical> {
        self.element.damage_since(scale, commit)
    }

    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        self.element.opaque_regions(scale)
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

impl<R: Renderer, E: RenderElement<R>> RenderElement<R> for PictureElement<E> {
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

struct PicturePlacement {
    geometry_origin: Point<i32, Physical>,
    surface_origin: Point<i32, Physical>,
    stretch: Scale<f64>,
    crop: Rectangle<i32, Physical>,
}

impl PicturePlacement {
    fn new(
        area: Rectangle<f64, Logical>,
        (fit, align): (ImageFit, Point<f64, Logical>),
        geometry: Rectangle<i32, Logical>,
        clip: Option<Rectangle<i32, Physical>>,
        parent: &DrawableParentArea,
    ) -> Option<Self> {
        let fitted = fit_image(fit, geometry.size.to_f64(), area, align);
        let crop = parent.physical(fitted.destination);
        let crop = match clip {
            Some(clip) => crop.intersection(clip)?,
            None => crop,
        };
        if crop.is_empty() || !crop.overlaps(parent.output_area) || fitted.source.size.w <= 0.0 || fitted.source.size.h <= 0.0 {
            return None;
        }
        let stretch = Scale { x: fitted.destination.size.w / fitted.source.size.w, y: fitted.destination.size.h / fitted.source.size.h };
        let shown_from = Point::from((fitted.source.loc.x * stretch.x, fitted.source.loc.y * stretch.y));
        let geometry_origin = (fitted.destination.loc - shown_from).to_physical(parent.scale).to_i32_round();
        let surface_origin = geometry_origin - geometry.loc.to_physical_precise_round(parent.scale);
        Some(Self { geometry_origin, surface_origin, stretch, crop })
    }

    fn rescaled<E: Element>(&self, element: E) -> RescaleRenderElement<E> {
        RescaleRenderElement::from_element(element, self.geometry_origin, self.stretch)
    }

    fn cropped<E: Element>(&self, element: E, scale: Scale<f64>) -> Option<CropRenderElement<RescaleRenderElement<E>>> {
        CropRenderElement::from_element(self.rescaled(element), scale, self.crop)
    }
}

impl HazelCompositor {
    pub fn window_picture_elements<R>(
        &self,
        renderer: &mut R,
        picture: &DrawableWindow,
        listed: &ListedDrawable,
        area: Rectangle<f64, Logical>,
        clip: Option<Rectangle<i32, Physical>>,
        parent: &DrawableParentArea,
    ) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let now_ms = self.frame_clock.now_ms();
        let mut rename = listed.picture_ids.renamer();
        let fit = (picture.fit, picture.align.value_at(now_ms));
        if let Some(window) = picture.live_window() {
            let Some(surface) = window.wl_surface() else { return vec![] };
            let geometry = window.geometry();
            let Some(placement) = PicturePlacement::new(area, fit, geometry, clip, parent) else {
                return vec![];
            };
            let popups: Vec<HazelElement<R>> = if picture.popups {
                popup_elements(renderer, &window, &surface, placement.surface_origin, parent.scale, parent.alpha)
                    .into_iter()
                    .map(|element| HazelElement::PicturePopup(PictureElement::renamed(placement.rescaled(element), &mut rename)))
                    .collect()
            } else {
                vec![]
            };
            let content = render_elements_from_surface_tree(renderer, &surface, placement.surface_origin, parent.scale, parent.alpha, Kind::Unspecified)
                .into_iter()
                .filter_map(|element| placement.cropped(element, parent.scale))
                .map(|element| HazelElement::PictureSurface(PictureElement::renamed(element, &mut rename)));
            return popups.into_iter().chain(content).collect();
        }
        let Some(frame) = &picture.closed_frame else { return vec![] };
        let Some(snapshot) = frame.snapshot.downcast_ref::<WindowSnapshot<R::TextureId>>() else {
            return vec![];
        };
        let Some(placement) = PicturePlacement::new(area, fit, frame.geometry, clip, parent) else {
            return vec![];
        };
        snapshot
            .elements(placement.surface_origin, parent.scale, parent.alpha)
            .into_iter()
            .filter_map(|element| placement.cropped(element, parent.scale))
            .map(|element| HazelElement::PictureSnapshot(PictureElement::renamed(element, &mut rename)))
            .collect()
    }
}
