use smithay::{
    desktop::Window,
    input::{Seat, pointer::PointerHandle, touch::TouchHandle},
    reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::{ResizeEdge, State},
    utils::{IsAlive, Logical, Point, Rectangle, Size},
};

use crate::{
    animation::{animated::Animated, value::Value},
    compositor::Hazel,
    pointer::grab::holds_exclusive_grab,
    window::{
        lua::{Window as LuaWindow, requests::WindowDragRequest},
        shell_window::ShellWindow,
    },
};

pub const fn resize_edge_name(edges: ResizeEdge) -> &'static str {
    match edges {
        ResizeEdge::Top => "top",
        ResizeEdge::Bottom => "bottom",
        ResizeEdge::Left => "left",
        ResizeEdge::Right => "right",
        ResizeEdge::TopLeft => "top_left",
        ResizeEdge::TopRight => "top_right",
        ResizeEdge::BottomLeft => "bottom_left",
        ResizeEdge::BottomRight => "bottom_right",
        _ => "none",
    }
}

fn includes_side(edges: ResizeEdge, side: ResizeEdge) -> bool {
    u32::from(edges) & u32::from(side) != 0
}

#[derive(Clone)]
pub enum DraggedBy {
    Pointer(PointerHandle<Hazel>),
    Finger { touch: TouchHandle<Hazel>, finger: u64 },
}

pub struct WindowDrag {
    window: Window,
    start: DragStart,
}

struct DragStep {
    window: Window,
    geometry: Rectangle<i32, Logical>,
    resizing: bool,
}

impl WindowDrag {
    fn step_to(&self, point: Point<f64, Logical>) -> DragStep {
        DragStep { window: self.window.clone(), geometry: self.start.window_geometry_at(point), resizing: self.start.resized_edges.is_some() }
    }
}

impl Drop for WindowDrag {
    fn drop(&mut self) {
        if self.start.resized_edges.is_some() && self.window.alive() {
            self.window.set_shell_state(State::Resizing, false);
        }
    }
}

struct DragStart {
    resized_edges: Option<ResizeEdge>,
    grabbed_at: Point<f64, Logical>,
    window: Rectangle<i32, Logical>,
    min_size: Size<i32, Logical>,
    max_size: Size<i32, Logical>,
}

fn clamp_length(length: i32, min: i32, max: i32) -> i32 {
    let at_least = length.max(min).max(1);
    if max > 0 { at_least.min(max.max(min)) } else { at_least }
}

impl DragStart {
    fn window_geometry_at(&self, point: Point<f64, Logical>) -> Rectangle<i32, Logical> {
        let moved = (point - self.grabbed_at).to_i32_round::<i32>();
        let start = self.window;
        let Some(edges) = self.resized_edges else {
            return Rectangle::new(start.loc + moved, start.size);
        };
        let left = includes_side(edges, ResizeEdge::Left);
        let right = includes_side(edges, ResizeEdge::Right);
        let top = includes_side(edges, ResizeEdge::Top);
        let bottom = includes_side(edges, ResizeEdge::Bottom);
        let wanted_width = match (left, right) {
            (true, _) => start.size.w - moved.x,
            (_, true) => start.size.w + moved.x,
            _ => start.size.w,
        };
        let wanted_height = match (top, bottom) {
            (true, _) => start.size.h - moved.y,
            (_, true) => start.size.h + moved.y,
            _ => start.size.h,
        };
        let size = Size::from((clamp_length(wanted_width, self.min_size.w, self.max_size.w), clamp_length(wanted_height, self.min_size.h, self.max_size.h)));
        let x = if left { start.loc.x + start.size.w - size.w } else { start.loc.x };
        let y = if top { start.loc.y + start.size.h - size.h } else { start.loc.y };
        Rectangle::new((x, y).into(), size)
    }
}

impl Hazel {
    pub fn emit_window_drag_request(&mut self, window: &Window, seat: &Seat<Self>, dragged_by: &DraggedBy, edges: Option<ResizeEdge>) {
        let name = if edges.is_some() { "resize_request" } else { "move_request" };
        let request = WindowDragRequest::new(LuaWindow::new(window), seat.clone(), dragged_by.clone(), edges);
        self.emit_window_event(window, name, request.clone());
        if request.default_action.is_prevented() {
            return;
        }
        match dragged_by {
            DraggedBy::Pointer(pointer) => self.start_pointer_drag(window, pointer, edges),
            DraggedBy::Finger { touch, finger } => self.start_finger_drag(window, touch, *finger, edges),
        }
    }

    fn start_pointer_drag(&mut self, window: &Window, pointer: &PointerHandle<Self>, edges: Option<ResizeEdge>) {
        if self.compositor.pointers.get(pointer).is_none_or(|state| state.pressed_buttons.is_empty()) {
            return;
        }
        let pressed_at = pointer.grab_start_data().map_or_else(|| pointer.current_location(), |start| start.location);
        let Some(drag) = self.begin_window_drag(window, pressed_at, edges) else { return };
        self.grab_pointer_exclusively(pointer);
        if let Some(state) = self.compositor.pointers.get_mut(pointer) {
            state.window_drag = Some(drag);
        }
    }

    fn start_finger_drag(&mut self, window: &Window, touch: &TouchHandle<Self>, finger: u64, edges: Option<ResizeEdge>) {
        let Some(touched_at) = self.compositor.touches.get_mut(touch).and_then(|state| state.finger_by_id(finger)).map(|finger| finger.down_position) else {
            return;
        };
        let Some(drag) = self.begin_window_drag(window, touched_at, edges) else { return };
        self.take_fingers_from_apps(touch);
        if let Some(finger) = self.compositor.touches.get_mut(touch).and_then(|state| state.finger_by_id(finger)) {
            finger.window_drag = Some(drag);
        }
    }

    fn begin_window_drag(&mut self, window: &Window, grabbed_at: Point<f64, Logical>, edges: Option<ResizeEdge>) -> Option<WindowDrag> {
        if edges == Some(ResizeEdge::None)
            || self.compositor.window_has_state(window, State::Maximized)
            || self.compositor.window_has_state(window, State::Fullscreen)
        {
            return None;
        }
        let (min_size, max_size) = window.size_limits();
        let drag = WindowDrag {
            window: window.clone(),
            start: DragStart {
                resized_edges: edges,
                grabbed_at,
                window: Rectangle::new(self.compositor.window_location(window), window.geometry().size),
                min_size,
                max_size,
            },
        };
        self.compositor.raise_window(window);
        if edges.is_some() {
            self.compositor.set_window_draw_size(window, None);
            self.tell_app_a_resize_started(window);
        }
        Some(drag)
    }

    fn tell_app_a_resize_started(&self, window: &Window) {
        window.set_shell_state(State::Resizing, true);
        // xdg_toplevel treats the size sent with `resizing` as a maximum, so an outdated one would shrink the app.
        if window.requested_size().is_some() {
            self.compositor.set_window_client_size(window, Animated::fixed(Value::size(window.geometry().size.to_f64())));
        }
    }

    pub fn continue_window_drag(&mut self, pointer: &PointerHandle<Self>, position: Point<f64, Logical>) {
        let Some(state) = self.compositor.pointers.get_mut(pointer) else {
            return;
        };
        let Some(drag) = &state.window_drag else {
            return;
        };
        if !holds_exclusive_grab(pointer) || !drag.window.alive() {
            state.window_drag = None;
            return;
        }
        let step = drag.step_to(position);
        self.apply_drag_step(&step);
    }

    pub fn continue_finger_drag(&mut self, touch: &TouchHandle<Self>, finger: u64) {
        let Some(finger) = self.compositor.touches.get_mut(touch).and_then(|state| state.finger_by_id(finger)) else {
            return;
        };
        let Some(drag) = &finger.window_drag else {
            return;
        };
        if !drag.window.alive() {
            finger.window_drag = None;
            return;
        }
        let step = drag.step_to(finger.position);
        self.apply_drag_step(&step);
    }

    fn apply_drag_step(&mut self, step: &DragStep) {
        self.compositor.set_window_position(&step.window, Animated::fixed(Value::point(step.geometry.loc.to_f64())));
        if step.resizing {
            self.compositor.set_window_client_size(&step.window, Animated::fixed(Value::size(step.geometry.size.to_f64())));
        }
    }

    pub fn end_window_drag_on_release(&mut self, pointer: &PointerHandle<Self>) {
        let Some(state) = self.compositor.pointers.get_mut(pointer) else {
            return;
        };
        if !state.pressed_buttons.is_empty() || state.window_drag.take().is_none() {
            return;
        }
        self.release_pointer_grab(pointer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry_after(edges: Option<ResizeEdge>, moved: (f64, f64), min: (i32, i32), max: (i32, i32)) -> (i32, i32, i32, i32) {
        let start = DragStart {
            resized_edges: edges,
            grabbed_at: (500.0, 400.0).into(),
            window: Rectangle::new((100, 100).into(), (400, 300).into()),
            min_size: min.into(),
            max_size: max.into(),
        };
        let geometry = start.window_geometry_at(start.grabbed_at + Point::from(moved));
        (geometry.loc.x, geometry.loc.y, geometry.size.w, geometry.size.h)
    }

    #[test]
    fn a_move_keeps_the_size_and_follows_the_pointer() {
        assert_eq!(geometry_after(None, (30.0, -20.0), (0, 0), (0, 0)), (130, 80, 400, 300));
    }

    #[test]
    fn a_resize_keeps_the_opposite_edges_still() {
        assert_eq!(geometry_after(Some(ResizeEdge::BottomRight), (30.0, 20.0), (0, 0), (0, 0)), (100, 100, 430, 320));
        assert_eq!(geometry_after(Some(ResizeEdge::TopLeft), (30.0, 20.0), (0, 0), (0, 0)), (130, 120, 370, 280));
        assert_eq!(geometry_after(Some(ResizeEdge::Left), (-50.0, 20.0), (0, 0), (0, 0)), (50, 100, 450, 300));
    }

    #[test]
    fn a_resize_stops_at_the_apps_limits_without_moving_the_far_edge() {
        assert_eq!(geometry_after(Some(ResizeEdge::TopLeft), (380.0, 280.0), (200, 150), (0, 0)), (300, 250, 200, 150));
        assert_eq!(geometry_after(Some(ResizeEdge::BottomRight), (500.0, 500.0), (0, 0), (600, 400)), (100, 100, 600, 400));
        assert_eq!(geometry_after(Some(ResizeEdge::Right), (-900.0, 0.0), (0, 0), (0, 0)), (100, 100, 1, 300));
    }
}
