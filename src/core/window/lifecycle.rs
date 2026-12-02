use smithay::desktop::Window;

use crate::{
    core::{
        Hazel,
        drawing::window_picture::ClosedWindowFrame,
        window::{closing::ClosingWindow, properties::window_properties},
    },
    lua::{api::window::Window as LuaWindow, object_data::DataOwner},
};

impl Hazel {
    pub fn open_window(&mut self, window: Window) {
        self.compositor.space.map_element(window.clone(), (0, 0), false);
        let _ = self.wm().windows.events.emit("new_window", LuaWindow(window));
    }

    pub fn close_window(&mut self, window: Window) {
        let (geometry, snapshot) = self.compositor.closing_windows.take_last_frame(&window);
        let closed_frame = snapshot.clone().map(|snapshot| ClosedWindowFrame { geometry, snapshot });
        self.compositor.drawing.window_closed(&window, closed_frame.as_ref());
        self.compositor.pin_drawn_box(&window, geometry.size);
        let window_above = self.compositor.window_above(&window);
        let assignments_before = window_properties(&window).borrow().assignments();
        self.compositor.forget_window(&window);
        self.drop_object_data_after(&DataOwner::Window(window.clone()), || self.emit_window_event(&window, "closed", ()));
        self.forget_window_listeners(&window);
        self.compositor.window_focused_by_seat.retain(|_, focused| focused != &window);
        let properties = window_properties(&window).borrow();
        let animated_in_handler = properties.assignments() != assignments_before;
        if animated_in_handler && !properties.settled(self.compositor.frame_clock.now_ms()) {
            drop(properties);
            self.compositor.closing_windows.windows.push(ClosingWindow { window, window_above, geometry, snapshot });
        } else {
            drop(properties);
            self.compositor.drawing.forget_window(&window);
        }
    }
}
