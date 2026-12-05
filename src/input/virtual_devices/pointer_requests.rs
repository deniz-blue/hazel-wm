use smithay::{
    backend::input::ButtonState,
    input::pointer::PointerHandle,
    utils::{Logical, Point, Rectangle},
};
use tracing::error;

use crate::{compositor::Hazel, input::virtual_devices::backend_id_of_virtual_device};

#[derive(Clone, Copy, Debug)]
pub struct PositionInExtent {
    pub position: (u32, u32),
    pub extent: (u32, u32),
}

impl PositionInExtent {
    pub fn within(self, area: Rectangle<f64, Logical>) -> Option<Point<f64, Logical>> {
        let (width, height) = self.extent;
        if width == 0 || height == 0 {
            return None;
        }
        let x = f64::from(self.position.0) / f64::from(width) * area.size.w;
        let y = f64::from(self.position.1) / f64::from(height) * area.size.h;
        Some(area.loc + Point::from((x, y)))
    }
}

impl Hazel {
    fn virtual_pointer_handle(&self, id: u64) -> Option<(String, PointerHandle<Self>)> {
        if !self.compositor.virtual_devices.is_allowed(id) {
            return None;
        }
        let backend_id = backend_id_of_virtual_device(id);
        let (_, pointer) = self.compositor.get_pointer_handle(&backend_id)?;
        Some((backend_id, pointer))
    }

    pub fn on_virtual_motion(&mut self, id: u64, delta: Point<f64, Logical>) {
        let Some((device, pointer)) = self.virtual_pointer_handle(id) else { return };
        let utime = self.compositor.presentation_clock.now().as_micros();
        if let Err(e) = self.move_pointer_by(&pointer, Some(device), delta, delta, utime) {
            error!("Motion of virtual pointer {id} failed: {e}");
        }
    }

    pub fn on_virtual_absolute_motion(&mut self, id: u64, motion: PositionInExtent) {
        let Some((device, pointer)) = self.virtual_pointer_handle(id) else { return };
        let Some(virtual_pointer) = self.compositor.virtual_devices.pointer(id) else { return };
        let named = virtual_pointer.named_output.as_ref().map(|output| output.upgrade().and_then(|output| self.compositor.drawn_view_of(&output)));
        let area = match named {
            Some(view) => view.map(|view| view.area),
            None => self.compositor.area_around_all_outputs(),
        };
        let Some(position) = area.and_then(|area| motion.within(area)) else { return };
        let output_position = named.flatten().map(|view| view.screen_point_of(position));
        let utime = self.compositor.presentation_clock.now().as_micros();
        if let Err(e) = self.move_pointer_to(&pointer, Some(device), position, output_position, utime) {
            error!("Motion of virtual pointer {id} failed: {e}");
        }
    }

    pub fn on_virtual_button(&mut self, id: u64, button: u32, state: ButtonState) {
        if !self.compositor.virtual_devices.is_allowed(id) {
            return;
        }
        let pressed = state == ButtonState::Pressed;
        if self.compositor.virtual_devices.pointer_mut(id).is_some_and(|pointer| pointer.change_button(button, pressed)) {
            self.deliver_virtual_button(id, button, state);
        }
    }

    pub fn release_buttons_of_virtual_pointer(&mut self, id: u64) {
        while let Some(button) = self.compositor.virtual_devices.pointer_mut(id).and_then(|pointer| pointer.held_buttons.pop()) {
            self.deliver_virtual_button(id, button, ButtonState::Released);
        }
    }

    fn deliver_virtual_button(&mut self, id: u64, button: u32, state: ButtonState) {
        let Some((device, pointer)) = self.virtual_pointer_handle(id) else { return };
        let utime = self.compositor.presentation_clock.now().as_micros();
        if let Err(e) = self.press_pointer_button(&pointer, Some(device), button, state, utime) {
            error!("Button of virtual pointer {id} failed: {e}");
        }
    }

    pub fn on_virtual_scroll_frame(&mut self, id: u64) {
        let Some(scroll) = self.compositor.virtual_devices.pointer_mut(id).and_then(|pointer| pointer.scroll_frame.finish()) else {
            return;
        };
        let Some((device, pointer)) = self.virtual_pointer_handle(id) else { return };
        let time = self.compositor.presentation_clock.now().as_millis();
        if let Err(e) = self.send_scroll(&pointer, Some(device), scroll, time) {
            error!("Scroll of virtual pointer {id} failed: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_in_an_extent_lands_at_the_same_share_of_the_area() {
        let area = Rectangle::new((100.0, 50.0).into(), (800.0, 600.0).into());
        let motion = PositionInExtent { position: (1, 3), extent: (4, 4) };
        assert_eq!(motion.within(area), Some((300.0, 500.0).into()));
        assert_eq!(PositionInExtent { position: (1, 1), extent: (0, 4) }.within(area), None);
    }
}
