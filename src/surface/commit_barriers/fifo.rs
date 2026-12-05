use std::time::Duration;

use smithay::{
    output::Output,
    reexports::wayland_server::{Client, Resource, protocol::wl_surface::WlSurface},
    wayland::{
        compositor::{Barrier, with_states},
        fifo::FifoBarrierCachedState,
    },
};

pub const LONGEST_WAIT_FOR_A_REFRESH: Duration = Duration::from_secs(1);

struct HeldBarrier {
    surface: WlSurface,
    barrier: Barrier,
    held_since: Duration,
    latched_on: Option<Output>,
}

#[derive(Default)]
pub struct FifoBarriers {
    held: Vec<HeldBarrier>,
}

fn unsignaled_barrier_of(surface: &WlSurface) -> Option<Barrier> {
    with_states(surface, |states| {
        if !states.cached_state.has::<FifoBarrierCachedState>() {
            return None;
        }
        states.cached_state.get::<FifoBarrierCachedState>().current().barrier.clone()
    })
    .filter(|barrier| !barrier.is_signaled())
}

impl FifoBarriers {
    pub fn track(&mut self, surface: &WlSurface, now: Duration) {
        let Some(barrier) = unsignaled_barrier_of(surface) else { return };
        if self.held.iter().all(|held| held.barrier != barrier) {
            self.held.push(HeldBarrier { surface: surface.clone(), barrier, held_since: now, latched_on: None });
        }
    }

    pub fn has_unlatched(&self) -> bool {
        self.held.iter().any(|held| held.latched_on.is_none())
    }

    pub fn latch(&mut self, surface: &WlSurface, output: &Output) {
        for held in self.held.iter_mut().filter(|held| held.latched_on.is_none() && &held.surface == surface) {
            held.latched_on = Some(output.clone());
        }
    }

    pub fn release_one_latched_on(&mut self, output: &Output) -> Option<Client> {
        self.release_one(|held| held.latched_on.as_ref() == Some(output))
    }

    pub fn release_one_overdue(&mut self, now: Duration) -> Option<Client> {
        self.release_one(|held| held.barrier.is_signaled() || now.saturating_sub(held.held_since) >= LONGEST_WAIT_FOR_A_REFRESH)
    }

    fn release_one(&mut self, is_due: impl Fn(&HeldBarrier) -> bool) -> Option<Client> {
        loop {
            let index = self.held.iter().position(|held| !held.surface.is_alive() || is_due(held))?;
            let released = self.held.swap_remove(index);
            released.barrier.signal();
            if let Some(client) = released.surface.client() {
                return Some(client);
            }
        }
    }
}
