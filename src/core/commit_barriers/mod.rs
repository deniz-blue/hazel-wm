mod fifo;
#[cfg(test)]
mod tests;
mod timed_surfaces;

use smithay::{
    output::Output,
    reexports::wayland_server::{Client, Resource, protocol::wl_surface::WlSurface},
    wayland::{
        commit_timing::Timestamp,
        compositor::{CompositorHandler, add_pre_commit_hook},
    },
};

use crate::{
    core::{
        GlobalHazel, Hazel,
        commit_barriers::{
            fifo::FifoBarriers,
            timed_surfaces::{TimedSurfaces, has_pending_timestamp, signal_timers_until},
        },
    },
    output::refresh_interval,
};

#[derive(Default)]
pub struct CommitBarriers {
    fifo: FifoBarriers,
    timed: TimedSurfaces,
}

impl Hazel {
    pub fn watch_for_commit_timestamps(surface: &WlSurface) {
        // smithay takes the timestamp in a pre-commit hook it adds at get_timer. Hooks run in the order they were added, so this one still sees it.
        add_pre_commit_hook::<Self, _>(surface, |hazel, _, surface| {
            if has_pending_timestamp(surface) {
                hazel.commit_barriers.timed.watch(surface);
            }
        });
    }

    pub fn track_fifo_barrier(&mut self, surface: &WlSurface) {
        let now = self.compositor.presentation_clock.now().into();
        self.commit_barriers.fifo.track(surface, now);
    }

    pub fn apply_commits_timed_for_next_refresh(&mut self, output: &Output) {
        if self.commit_barriers.timed.is_empty() {
            return;
        }
        let next_refresh = Timestamp::from(self.compositor.presentation_clock.now() + refresh_interval(output));
        let mut unblocked = vec![];
        self.compositor.for_each_surface_shown_on(output, |surface, states| {
            if signal_timers_until(states, next_refresh) {
                unblocked.extend(surface.client());
            }
        });
        for client in unblocked {
            self.apply_unblocked_commits(&client);
        }
    }

    pub fn latch_fifo_barriers(&mut self, output: &Output) {
        let fifo = &mut self.commit_barriers.fifo;
        if fifo.has_unlatched() {
            self.compositor.for_each_surface_shown_on(output, |surface, _| fifo.latch(surface, output));
        }
    }

    pub fn release_latched_fifo_barriers(&mut self, output: &Output) {
        while let Some(client) = self.commit_barriers.fifo.release_one_latched_on(output) {
            self.apply_unblocked_commits(&client);
        }
    }

    pub fn release_overdue_commit_barriers(&mut self) {
        let now = self.compositor.presentation_clock.now();
        while let Some(client) = self.commit_barriers.fifo.release_one_overdue(now.into()) {
            self.apply_unblocked_commits(&client);
        }
        while let Some(client) = self.commit_barriers.timed.release_one_due(now.into()) {
            self.apply_unblocked_commits(&client);
        }
    }

    fn apply_unblocked_commits(&mut self, client: &Client) {
        GlobalHazel::execute(self, |hazel| {
            let display_handle = hazel.display_handle.clone();
            hazel.client_compositor_state(client).blocker_cleared(hazel, &display_handle);
        });
    }
}
