use smithay::{
    desktop::{LayerSurface, Window},
    input::Seat,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, SERIAL_COUNTER},
};

use crate::{
    compositor::{Hazel, state::HazelCompositor},
    input::lua::seats::Seat as LuaSeat,
    window::shell_window::ShellWindow,
};

#[derive(Clone, PartialEq, Eq)]
pub enum FocusTarget {
    Window(Window),
    Layer(LayerSurface),
}

impl FocusTarget {
    fn surface(&self) -> Option<WlSurface> {
        match self {
            Self::Window(window) => window.root_surface(),
            Self::Layer(layer) => Some(layer.wl_surface().clone()),
        }
    }
}

impl HazelCompositor {
    fn focus_target_of_surface(&self, surface: &WlSurface) -> Option<FocusTarget> {
        self.window_of_surface(surface).map(FocusTarget::Window).or_else(|| self.layer_of_surface(surface).map(FocusTarget::Layer))
    }

    pub fn target_under(&self, pos: Point<f64, Logical>) -> Option<FocusTarget> {
        let (surface, _) = self.input_under(pos)?;
        self.focus_target_of_surface(&surface)
    }

    pub fn keyboard_focus_target_of(&self, seat: &Seat<Hazel>) -> Option<FocusTarget> {
        let surface = seat.get_keyboard()?.current_focus()?;
        self.focus_target_of_surface(&surface)
    }

    pub fn has_keyboard_focus_on(&self, seat: &Seat<Hazel>, surface: &WlSurface) -> bool {
        let target = self.focus_target_of_surface(surface);
        target.is_some() && self.keyboard_focus_target_of(seat) == target
    }

    pub fn seats_focusing_window(&self, window: &Window) -> Vec<Seat<Hazel>> {
        let mut seats: Vec<_> =
            self.seats.values().filter(|seat| self.keyboard_focus_target_of(seat) == Some(FocusTarget::Window(window.clone()))).cloned().collect();
        seats.sort_by(|a, b| a.name().cmp(b.name()));
        seats
    }

    pub fn shortcuts_inhibited(&self, keyboard: &smithay::input::keyboard::KeyboardHandle<Hazel>) -> bool {
        self.seat_of_keyboard(keyboard)
            .is_some_and(|seat| smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitorSeat::keyboard_shortcuts_inhibited(&seat))
    }

    pub fn topmost_window(&self) -> Option<Window> {
        self.space.elements().last().cloned()
    }
}

impl Hazel {
    pub fn set_keyboard_focus(&mut self, seat: &Seat<Self>, target: Option<&FocusTarget>) {
        if self.compositor.session_lock.is_active() {
            return;
        }
        let surface = match target {
            Some(FocusTarget::Window(window)) if !self.compositor.is_window_visible(window) => {
                return;
            }
            Some(target) => match target.surface() {
                Some(surface) => Some(surface),
                None => return,
            },
            None => None,
        };
        let Some(keyboard) = seat.get_keyboard() else { return };
        let had_focus = keyboard.current_focus().is_some();
        keyboard.set_focus(self, surface.clone(), SERIAL_COUNTER.next_serial());
        if surface.is_none() && had_focus {
            self.apply_keyboard_focus(seat, None);
        }
    }

    pub fn clear_keyboard_focus_of_every_seat(&mut self) {
        let seats: Vec<_> = self.compositor.seats.values().cloned().collect();
        for seat in seats {
            self.set_keyboard_focus(&seat, None);
        }
    }

    pub fn emit_pending_focus_changes(&mut self) {
        while !self.compositor.pending_focus_changes.is_empty() {
            let changes = std::mem::take(&mut self.compositor.pending_focus_changes);
            for (seat_name, window) in changes {
                let Some(seat) = self.compositor.seats.get(&seat_name).cloned() else { continue };
                let focused_before = match &window {
                    Some(window) => self.compositor.window_focused_by_seat.insert(seat_name, window.clone()),
                    None => self.compositor.window_focused_by_seat.remove(&seat_name),
                };
                if focused_before == window {
                    continue;
                }
                if let Some(before) = focused_before {
                    self.emit_window_event(&before, "focus", (LuaSeat(seat.clone()), false));
                }
                if let Some(window) = window {
                    self.emit_window_event(&window, "focus", (LuaSeat(seat), true));
                }
            }
        }
    }
}
