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

use crate::core::{
    blur::{BlurRequest, SurfaceTreePlacement},
    compositor::HazelCompositor,
    corner_cutout::CornerCutout,
    drawing::elements::physical_area,
    render::{HazelElement, HazelRenderer},
    window::{
        closing::{ClosingWindow, StackEntry, WindowSnapshot, interleave_closing_windows},
        stacking::RelativeToTopLayer,
    },
};

struct Placement {
    render_location: Point<i32, Physical>,
    origin: Point<i32, Physical>,
    stretch: Scale<f64>,
}

impl Placement {
    fn new(drawn: Rectangle<f64, Logical>, geometry: Rectangle<i32, Logical>, output: Point<i32, Logical>, scale: Scale<f64>) -> Self {
        let ratio = |drawn: f64, actual: i32| if actual > 0 { drawn / f64::from(actual) } else { 1.0 };
        let output = output.to_f64();
        Self {
            render_location: (drawn.loc - geometry.loc.to_f64() - output).to_physical(scale).to_i32_round(),
            origin: (drawn.loc - output).to_physical(scale).to_i32_round(),
            stretch: Scale { x: ratio(drawn.size.w, geometry.size.w), y: ratio(drawn.size.h, geometry.size.h) },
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
    let mut elements = Vec::new();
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
        origin: Point<i32, Logical>,
        scale: Scale<f64>,
    ) -> Option<CornerCutout> {
        let radius = self.drawn_corner_radius(window);
        let area = physical_area(Rectangle::new(drawn.loc - origin.to_f64(), drawn.size), scale);
        CornerCutout::new(renderer, radius, area, scale.x)
    }

    fn live_window_elements<R>(
        &self,
        renderer: &mut R,
        window: &Window,
        output: &Output,
        origin: Point<i32, Logical>,
        scale: Scale<f64>,
    ) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let drawn = self.drawn_box(window);
        let alpha = self.drawn_opacity(window) as f32;
        let placement = Placement::new(drawn, window.geometry(), origin, scale);
        let Some(surface) = window.wl_surface() else {
            return Vec::new();
        };
        let popups = popup_elements(renderer, window, &surface, placement.render_location, scale, alpha);
        let content = render_elements_from_surface_tree(renderer, &surface, placement.render_location, scale, alpha, Kind::Unspecified);
        let popups: Vec<HazelElement<R>> = if placement.is_stretched() {
            rescaled(popups, &placement).into_iter().map(HazelElement::Rescaled).collect()
        } else {
            popups.into_iter().map(HazelElement::Space).collect()
        };
        let cutout = self.window_corner_cutout(renderer, window, drawn, origin, scale);
        let request = BlurRequest {
            surface: &surface,
            placement: SurfaceTreePlacement {
                location: placement.render_location,
                stretch: placement.is_stretched().then_some((placement.origin, placement.stretch)),
                scale,
            },
            clip: cutout.as_ref().map(CornerCutout::shape),
            alpha,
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
        origin: Point<i32, Logical>,
        scale: Scale<f64>,
    ) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let Some(snapshot) = closing.snapshot.as_ref().and_then(|snapshot| snapshot.downcast_ref::<WindowSnapshot<R::TextureId>>()) else {
            return Vec::new();
        };
        let drawn = self.drawn_box(&closing.window);
        let alpha = self.drawn_opacity(&closing.window) as f32;
        let placement = Placement::new(drawn, closing.geometry, origin, scale);
        let content = rescaled(snapshot.elements(placement.render_location, scale, alpha), &placement);
        let content: Vec<HazelElement<R>> = match self.window_corner_cutout(renderer, &closing.window, drawn, origin, scale) {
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
        let Some(output_geometry) = self.drawn_output_area(output) else {
            return Vec::new();
        };
        self.closing_windows.learn_renderer(Renderer::context_id(renderer));
        let scale = Scale::from(output.current_scale().fractional_scale());
        let live: Vec<&Window> = self.space.elements().rev().filter(|window| self.relative_to_top_layer(window) == side).collect();
        let (closing, mut elements, behind_windows): (Vec<(&Window, Option<&Window>)>, _, _) = match side {
            RelativeToTopLayer::Above => (Vec::new(), Vec::new(), Vec::new()),
            RelativeToTopLayer::Below => {
                let global = self.desktop_drawable_elements(renderer, output);
                (self.closing_windows.windows.iter().map(|closing| (&closing.window, closing.window_above.as_ref())).collect(), global.in_front, global.behind)
            }
        };
        let origin = output_geometry.loc;
        for entry in interleave_closing_windows(&live, &closing) {
            match entry {
                StackEntry::Live(index) => elements.extend(self.live_window_elements(renderer, live[index], output, origin, scale)),
                StackEntry::Closing(index) => {
                    elements.extend(self.closing_window_elements(renderer, &self.closing_windows.windows[index], output, origin, scale));
                }
            }
        }
        elements.extend(behind_windows);
        elements
    }
}
