use smithay::{
    desktop::{PopupKind, Window},
    input::Seat,
    output::Output,
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge,
        wayland_server::{
            Resource,
            protocol::{wl_output::WlOutput, wl_seat, wl_surface::WlSurface},
        },
    },
    utils::{SERIAL_COUNTER, Serial},
    wayland::shell::xdg::{PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState},
};
use tracing::{error, info};

use crate::{
    compositor::{Hazel, state::HazelCompositor},
    output::lua::Output as LuaOutput,
    window::{drag::DraggedBy, shell_window::ShellWindow},
};

impl XdgShellHandler for Hazel {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.compositor.protocols.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        info!("New toplevel: {:?}", surface.wl_surface().id());
        self.open_window(Window::new_wayland_window(surface));
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        let Some(window) = self.window_for_toplevel(&surface) else {
            return;
        };
        self.close_window(window);
    }

    fn maximize_request(&mut self, surface: ToplevelSurface) {
        self.emit_toplevel_event("maximize_request", &surface);
    }

    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        self.emit_toplevel_event("unmaximize_request", &surface);
    }

    fn fullscreen_request(&mut self, surface: ToplevelSurface, output: Option<WlOutput>) {
        let Some(window) = self.window_for_toplevel(&surface) else {
            return;
        };
        let output = output.as_ref().and_then(Output::from_resource).map(|output| LuaOutput::new(&output));
        self.emit_window_event(&window, "fullscreen_request", output);
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        self.emit_toplevel_event("unfullscreen_request", &surface);
    }

    fn minimize_request(&mut self, surface: ToplevelSurface) {
        self.emit_toplevel_event("minimize_request", &surface);
    }

    fn parent_changed(&mut self, surface: ToplevelSurface) {
        self.emit_toplevel_event("parent_changed", &surface);
    }

    fn title_changed(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.window_for_toplevel(&surface) {
            window.remember_shell_names();
        }
        self.emit_toplevel_event("title_changed", &surface);
    }

    fn app_id_changed(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.window_for_toplevel(&surface) {
            window.remember_shell_names();
        }
        self.emit_toplevel_event("app_id_changed", &surface);
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        info!("New popup: {:?}", surface.wl_surface().id());

        self.compositor.unconstrain_popup(&surface);
        let _ = self.compositor.protocols.popups.track_popup(PopupKind::Xdg(surface));
    }

    fn reposition_request(&mut self, surface: PopupSurface, positioner: PositionerState, token: u32) {
        info!("Reposition request for popup: {:?}", surface.wl_surface().id());
        surface.with_pending_state(|state| {
            let geometry = positioner.get_geometry();
            state.geometry = geometry;
            state.positioner = positioner;
        });
        self.compositor.unconstrain_popup(&surface);
        surface.send_repositioned(token);
    }

    fn move_request(&mut self, surface: ToplevelSurface, seat: wl_seat::WlSeat, serial: Serial) {
        self.emit_drag_request(&surface, &seat, serial, None);
    }

    fn resize_request(&mut self, surface: ToplevelSurface, seat: wl_seat::WlSeat, serial: Serial, edges: ResizeEdge) {
        self.emit_drag_request(&surface, &seat, serial, Some(edges));
    }

    fn grab(&mut self, surface: PopupSurface, seat: wl_seat::WlSeat, serial: Serial) {
        self.grab_popup(surface, &seat, serial);
    }

    fn popup_destroyed(&mut self, surface: PopupSurface) {
        let Some(parent) = surface.get_parent_surface() else { return };
        let root = self.compositor.shell_root_of(&parent);
        self.compositor.protocols.popups.cleanup();
        let seats: Vec<_> = self.compositor.seats.values().cloned().collect();
        for seat in seats {
            if let Some(pointer) = seat.get_pointer() {
                self.focus_pointer_on_what_is_at(&pointer, pointer.current_location());
            }
            let Some(keyboard) = seat.get_keyboard() else { continue };
            if keyboard.current_focus().as_ref() == Some(surface.wl_surface()) {
                keyboard.set_focus(self, Some(root.clone()), SERIAL_COUNTER.next_serial());
            }
        }
    }
}

impl Hazel {
    fn what_pressed(&self, seat: &Seat<Self>, serial: Serial) -> Option<DraggedBy> {
        if let Some(pointer) = seat.get_pointer().filter(|pointer| pointer.has_grab(serial)) {
            return Some(DraggedBy::Pointer(pointer));
        }
        let touch = seat.get_touch()?;
        let finger = self.compositor.touches.get(&touch)?.app_finger_pressed_with(serial)?;
        Some(DraggedBy::Finger { touch, finger })
    }

    fn emit_drag_request(&mut self, surface: &ToplevelSurface, seat: &wl_seat::WlSeat, serial: Serial, edges: Option<ResizeEdge>) {
        let Some(seat) = Seat::<Self>::from_resource(seat) else {
            return;
        };
        let Some(window) = self.window_for_toplevel(surface) else {
            return;
        };
        let Some(dragged_by) = self.what_pressed(&seat, serial) else {
            return;
        };
        self.emit_window_drag_request(&window, &seat, &dragged_by, edges);
    }

    fn emit_toplevel_event(&self, name: &str, surface: &ToplevelSurface) {
        if let Some(window) = self.window_for_toplevel(surface) {
            self.emit_window_event(&window, name, ());
        }
    }
}

pub fn handle_commit(compositor: &mut HazelCompositor, surface: &WlSurface) {
    if let Some(window) = compositor.window_with_root_surface(surface).cloned()
        && let Some(toplevel) = window.toplevel()
        && !toplevel.is_initial_configure_sent()
    {
        window.send_initial_configure();
    }

    let popups = &mut compositor.protocols.popups;
    popups.commit(surface);
    if let Some(popup) = popups.find_popup(surface) {
        match popup {
            PopupKind::Xdg(ref xdg) => {
                if !xdg.is_initial_configure_sent()
                    && let Err(e) = xdg.send_configure()
                {
                    error!("Initial popup configure failed: {e:?}");
                }
            }
            PopupKind::InputMethod(ref _input_method) => {}
        }
    }
}
