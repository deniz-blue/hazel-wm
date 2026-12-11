use smithay::{
    backend::renderer::{
        Renderer, RendererSuper,
        element::{
            Element, Kind,
            surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
            utils::RescaleRenderElement,
        },
    },
    desktop::{PopupManager, Window},
    output::Output,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Physical, Point, Rectangle, Scale},
    wayland::seat::WaylandFocus,
};

use crate::{
    compositor::state::HazelCompositor,
    drawing::elements::physical_area,
    output::view::OutputView,
    render::{
        blur::{BlurRequest, SurfaceTreePlacement},
        corner_cutout::CornerCutout,
        elements::{HazelElement, HazelRenderer},
    },
    window::{
        closing::{ClosingWindow, StackEntry, WindowSnapshot, interleave_closing_windows},
        properties::window_properties,
        stacking::RelativeToTopLayer,
    },
};

struct Placement {
    render_location: Point<i32, Physical>,
    origin: Point<i32, Physical>,
    stretch: Scale<f64>,
}

impl Placement {
    fn new(drawn: Rectangle<f64, Logical>, geometry: Rectangle<i32, Logical>, view: &OutputView, scale: Scale<f64>) -> Self {
        let ratio = |drawn: f64, actual: i32| if actual > 0 { drawn / f64::from(actual) } else { 1.0 };
        let on_screen = view.screen_rect_of(drawn);
        Self {
            render_location: (on_screen.loc - geometry.loc.to_f64()).to_physical(scale).to_i32_round(),
            origin: on_screen.loc.to_physical(scale).to_i32_round(),
            stretch: Scale { x: ratio(on_screen.size.w, geometry.size.w), y: ratio(on_screen.size.h, geometry.size.h) },
        }
    }

    fn is_stretched(&self) -> bool {
        self.stretch != Scale::from(1.0)
    }
}

fn rescaled<E: Element>(elements: Vec<E>, placement: &Placement) -> Vec<RescaleRenderElement<E>> {
    elements.into_iter().map(|element| RescaleRenderElement::from_element(element, placement.origin, placement.stretch)).collect()
}

pub fn popup_elements<R>(
    renderer: &mut R,
    window: &Window,
    surface: &WlSurface,
    location: Point<i32, Physical>,
    scale: Scale<f64>,
    alpha: f32,
) -> Vec<WaylandSurfaceRenderElement<R>>
where
    R: HazelRenderer,
    <R as RendererSuper>::TextureId: Send + Clone + 'static,
{
    let mut elements = vec![];
    for (popup, popup_offset) in PopupManager::popups_for_surface(surface) {
        let offset = (window.geometry().loc + popup_offset - popup.geometry().loc).to_physical_precise_round(scale);
        elements.extend(render_elements_from_surface_tree(renderer, popup.wl_surface(), location + offset, scale, alpha, Kind::Unspecified));
    }
    elements
}

impl HazelCompositor {
    fn window_corner_cutout<R: HazelRenderer>(
        &self,
        renderer: &mut R,
        window: &Window,
        drawn: Rectangle<f64, Logical>,
        view: &OutputView,
        scale: Scale<f64>,
    ) -> Option<CornerCutout> {
        let radius = self.drawn_corner_radius(window);
        let area = physical_area(view.screen_rect_of(drawn), scale);
        CornerCutout::new(renderer, radius, area, scale.x * view.zoom())
    }

    fn live_window_elements<R>(&self, renderer: &mut R, window: &Window, output: &Output, view: &OutputView, scale: Scale<f64>) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let drawn = self.drawn_box(window);
        let alpha = self.drawn_opacity(window) as f32;
        let placement = Placement::new(drawn, window.geometry(), view, scale);
        let Some(surface) = window.wl_surface() else {
            return vec![];
        };
        let popups = popup_elements(renderer, window, &surface, placement.render_location, scale, alpha);
        let content = render_elements_from_surface_tree(renderer, &surface, placement.render_location, scale, alpha, Kind::Unspecified);
        let popups: Vec<HazelElement<R>> = if placement.is_stretched() {
            rescaled(popups, &placement).into_iter().map(HazelElement::Rescaled).collect()
        } else {
            popups.into_iter().map(HazelElement::Space).collect()
        };
        let cutout = self.window_corner_cutout(renderer, window, drawn, view, scale);
        let (radius, behind) = {
            let properties = window_properties(window).borrow();
            (properties.blur_radius, properties.blur_behind.then(|| window.geometry()))
        };
        let request = BlurRequest {
            surface: &surface,
            placement: SurfaceTreePlacement {
                location: placement.render_location,
                stretch: placement.is_stretched().then_some((placement.origin, placement.stretch)),
                scale,
            },
            clip: cutout.as_ref().map(CornerCutout::shape),
            alpha,
            radius,
            behind,
        };
        let blur = self.blur.element_behind(renderer, output, &request).map(HazelElement::Blur);
        let content: Vec<HazelElement<R>> = match cutout {
            Some(cutout) => cutout.cut(window, output, rescaled(content, &placement)).into_iter().map(HazelElement::CutoutSurface).collect(),
            None if placement.is_stretched() => rescaled(content, &placement).into_iter().map(HazelElement::Rescaled).collect(),
            None => content.into_iter().map(HazelElement::Space).collect(),
        };
        let drawables = self.window_drawable_elements(renderer, window, output, drawn, alpha);
        popups.into_iter().chain(drawables.in_front).chain(content).chain(blur).chain(drawables.behind).collect()
    }

    fn closing_window_elements<R>(
        &self,
        renderer: &mut R,
        closing: &ClosingWindow,
        output: &Output,
        view: &OutputView,
        scale: Scale<f64>,
    ) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let Some(snapshot) = closing.snapshot.as_ref().and_then(|snapshot| snapshot.downcast_ref::<WindowSnapshot<R::TextureId>>()) else {
            return vec![];
        };
        let drawn = self.drawn_box(&closing.window);
        let alpha = self.drawn_opacity(&closing.window) as f32;
        let placement = Placement::new(drawn, closing.geometry, view, scale);
        let content = rescaled(snapshot.elements(placement.render_location, scale, alpha), &placement);
        let content: Vec<HazelElement<R>> = match self.window_corner_cutout(renderer, &closing.window, drawn, view, scale) {
            Some(cutout) => cutout.cut(&closing.window, output, content).into_iter().map(HazelElement::CutoutSnapshot).collect(),
            None => content.into_iter().map(HazelElement::Snapshot).collect(),
        };
        let drawables = self.window_drawable_elements(renderer, &closing.window, output, drawn, alpha);
        drawables.in_front.into_iter().chain(content).chain(drawables.behind).collect()
    }

    pub fn window_elements<R>(&self, renderer: &mut R, output: &Output, side: RelativeToTopLayer) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let Some(view) = self.drawn_view_of(output) else {
            return vec![];
        };
        self.closing_windows.learn_renderer(Renderer::context_id(renderer));
        let scale = Scale::from(output.current_scale().fractional_scale());
        let live: Vec<&Window> = self.space.elements().rev().filter(|window| self.relative_to_top_layer(window) == side).collect();
        let (closing, mut elements, behind_windows): (Vec<(&Window, Option<&Window>)>, _, _) = match side {
            RelativeToTopLayer::Above => (vec![], vec![], vec![]),
            RelativeToTopLayer::Below => {
                let global = self.desktop_drawable_elements(renderer, output);
                (self.closing_windows.windows.iter().map(|closing| (&closing.window, closing.window_above.as_ref())).collect(), global.in_front, global.behind)
            }
        };
        for entry in interleave_closing_windows(&live, &closing) {
            match entry {
                StackEntry::Live(index) => elements.extend(self.live_window_elements(renderer, live[index], output, &view, scale)),
                StackEntry::Closing(index) => {
                    elements.extend(self.closing_window_elements(renderer, &self.closing_windows.windows[index], output, &view, scale));
                }
            }
        }
        elements.extend(behind_windows);
        elements
    }
}
