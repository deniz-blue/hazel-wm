use smithay::{
    backend::renderer::{
        RendererSuper,
        element::{AsRenderElements, Kind, memory::MemoryRenderBufferRenderElement},
    },
    desktop::{Window, space::SurfaceTree},
    input::{
        Seat,
        pointer::{CursorIcon, CursorImageStatus, PointerHandle},
    },
    utils::{IsAlive, Logical, Physical, Point, Scale, Size},
};

use crate::{
    animation::value::Value,
    compositor::{Hazel, state::HazelCompositor},
    pointer::{
        cursor::{
            images::{CursorShape, default_cursor_size, default_cursor_theme},
            surfaces::{DragIcon, cursor_hotspot},
        },
        state::PointerState,
    },
    render::elements::{HazelElement, HazelRenderer},
    touch::TouchState,
    window::properties::point_in_window,
};

impl HazelCompositor {
    fn pointer_image_elements<R>(
        &self,
        renderer: &mut R,
        (pointer, state): (&PointerHandle<Hazel>, &PointerState),
        cursor_physical: Point<f64, Physical>,
        output_scale: Scale<f64>,
    ) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let icon = match (state.cursor.shape, state.app_cursor(pointer)) {
            (Some(CursorShape::Hidden), _) | (None, CursorImageStatus::Hidden) => return vec![],
            (Some(CursorShape::Named(icon)), _) => icon,
            (None, CursorImageStatus::Named(icon)) => *icon,
            (None, CursorImageStatus::Surface(surface)) if surface.alive() => {
                let location = (cursor_physical - cursor_hotspot(surface).to_f64().to_physical(output_scale)).to_i32_round();
                return SurfaceTree::from_surface(surface).render_elements::<HazelElement<_>>(renderer, location, output_scale, 1.0);
            }
            (None, CursorImageStatus::Surface(_)) => CursorIcon::Default,
        };
        let now_ms = self.frame_clock.now_ms();
        let size = state.cursor.size.drawn(now_ms, Value::number(default_cursor_size())).as_number().max(1.0);
        let theme = state.cursor.theme.clone().unwrap_or_else(default_cursor_theme);
        let image = self.cursor_images.image(&theme, icon, size * output_scale.x, now_ms);
        let image_to_logical = size / f64::from(image.nominal_size);
        let logical_size = Size::from((
            (f64::from(image.width) * image_to_logical).round().max(1.0) as i32,
            (f64::from(image.height) * image_to_logical).round().max(1.0) as i32,
        ));
        let hotspot = Point::<f64, Logical>::from((f64::from(image.hotspot.0) * image_to_logical, f64::from(image.hotspot.1) * image_to_logical));
        let location = cursor_physical - hotspot.to_physical(output_scale);
        MemoryRenderBufferRenderElement::from_buffer(renderer, location, &image.buffer, None, None, Some(logical_size), Kind::Cursor)
            .map(HazelElement::Memory)
            .into_iter()
            .collect()
    }

    fn drag_icon_elements<R>(
        &self,
        renderer: &mut R,
        icon: Option<&DragIcon>,
        drag_point_physical: Point<f64, Physical>,
        output_scale: Scale<f64>,
    ) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let Some(icon) = icon.filter(|_| !self.session_lock.is_active()) else {
            return vec![];
        };
        let location = (drag_point_physical + icon.offset_from_drag_point.to_f64().to_physical(output_scale)).to_i32_round();
        SurfaceTree::from_surface(&icon.surface).render_elements(renderer, location, output_scale, 1.0)
    }

    pub fn cursor_elements_over_window<R>(&self, renderer: &mut R, window: &Window, window_scale: Scale<f64>) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let mut elements = vec![];
        for pointer in self.seats.values().filter_map(Seat::get_pointer) {
            let focused = pointer.current_focus().and_then(|surface| self.window_of_surface(&surface));
            let Some(state) = self.pointers.get(&pointer).filter(|_| focused.as_ref() == Some(window)) else {
                continue;
            };
            let Some(in_window) = point_in_window(self.drawn_box(window), window.geometry(), pointer.current_location()) else {
                continue;
            };
            let from_corner = in_window - window.geometry().loc.to_f64();
            let cursor_physical = from_corner.to_physical(window_scale).to_i32_round::<i32>().to_f64();
            elements.extend(self.pointer_image_elements(renderer, (&pointer, state), cursor_physical, window_scale));
        }
        elements
    }

    pub fn cursor_elements<R>(&self, renderer: &mut R, output: &smithay::output::Output) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let mut elements = vec![];
        let Some(view) = self.drawn_view_of(output) else {
            return elements;
        };
        let output_scale = Scale::from(output.current_scale().fractional_scale());

        for seat in self.seats.values() {
            if let Some((finger, icon)) = seat.get_touch().and_then(|touch| self.touches.get(&touch)).and_then(TouchState::dragging_finger)
                && view.area.contains(finger.position)
            {
                let finger_physical = view.screen_point_of(finger.position).to_physical(output_scale).to_i32_round::<i32>().to_f64();
                elements.extend(self.drag_icon_elements(renderer, Some(icon), finger_physical, output_scale));
            }
            let Some(pointer) = seat.get_pointer() else {
                continue;
            };
            let Some(state) = self.pointers.get(&pointer) else {
                continue;
            };
            elements.extend(self.cursor_drawable_elements(renderer, &pointer, output));
            let cursor_global = pointer.current_location();
            if !view.area.contains(cursor_global) {
                continue;
            }
            let cursor_physical = view.screen_point_of(cursor_global).to_physical(output_scale).to_i32_round::<i32>().to_f64();
            elements.extend(self.pointer_image_elements(renderer, (&pointer, state), cursor_physical, output_scale));
            elements.extend(self.drag_icon_elements(renderer, state.live_drag_icon(), cursor_physical, output_scale));
        }

        elements
    }
}
