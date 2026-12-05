use smithay::{
    reexports::wayland_server::{Client, Resource, protocol::wl_surface::WlSurface},
    wayland::{
        commit_timing::{CommitTimerBarrierStateUserData, CommitTimerStateUserData, Timestamp},
        compositor::{SurfaceData, with_states},
    },
};

use crate::core::locking::LockRecovering;

#[derive(Default)]
pub struct TimedSurfaces {
    waiting: Vec<WlSurface>,
}

pub fn has_pending_timestamp(surface: &WlSurface) -> bool {
    with_states(surface, |states| states.data_map.get::<CommitTimerStateUserData>().is_some_and(|state| state.borrow().timestamp.is_some()))
}

pub fn signal_timers_until(states: &SurfaceData, deadline: Timestamp) -> bool {
    states.data_map.get::<CommitTimerBarrierStateUserData>().is_some_and(|timers| timers.lock_recovering().signal_until(deadline))
}

fn is_waiting_for_a_timer(surface: &WlSurface) -> bool {
    with_states(surface, |states| {
        states.data_map.get::<CommitTimerBarrierStateUserData>().is_some_and(|timers| timers.lock_recovering().next_deadline().is_some())
    })
}

impl TimedSurfaces {
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    pub fn watch(&mut self, surface: &WlSurface) {
        if !self.waiting.contains(surface) {
            self.waiting.push(surface.clone());
        }
    }

    pub fn release_one_due(&mut self, now: Timestamp) -> Option<Client> {
        self.waiting.retain(|surface| surface.is_alive() && is_waiting_for_a_timer(surface));
        self.waiting.iter().find(|surface| with_states(surface, |states| signal_timers_until(states, now))).and_then(Resource::client)
    }
}
