use smithay::{
    input::{
        Seat,
        dnd::{DnDGrab, DndGrabHandler, DndTarget, GrabType, Source},
        pointer::Focus,
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, Serial},
    wayland::selection::data_device::WaylandDndGrabHandler,
};

use crate::compositor::Hazel;

impl WaylandDndGrabHandler for Hazel {
    fn dnd_requested<S: Source>(&mut self, source: S, icon: Option<WlSurface>, seat: Seat<Self>, serial: Serial, type_: GrabType) {
        match type_ {
            GrabType::Pointer => {
                let Some(pointer) = seat.get_pointer() else { return };
                let Some(start_data) = pointer.grab_start_data() else { return };
                let grab = DnDGrab::new_pointer(&self.display_handle, start_data, source, seat.clone());
                pointer.set_grab(self, grab, serial, Focus::Keep);
                self.compositor.set_drag_icon(&seat, icon);
            }
            GrabType::Touch => {
                let Some(touch) = seat.get_touch() else { return };
                let Some(start_data) = touch.grab_start_data() else { return };
                let slot = start_data.slot;
                let grab = DnDGrab::new_touch(&self.display_handle, start_data, source, seat);
                touch.set_grab(self, grab, serial);
                self.compositor.set_finger_drag_icon(&touch, slot, icon);
            }
        }
    }
}

impl DndGrabHandler for Hazel {
    fn dropped(&mut self, _target: Option<DndTarget<'_, Self>>, _validated: bool, seat: Seat<Self>, _location: Point<f64, Logical>) {
        self.compositor.end_drag_icons_of(&seat);
    }

    fn cancelled(&mut self, seat: Seat<Self>, _location: Point<f64, Logical>) {
        self.compositor.end_drag_icons_of(&seat);
    }
}
