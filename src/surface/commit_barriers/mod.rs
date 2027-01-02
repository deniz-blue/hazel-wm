mod acquire_points;
mod fifo;
#[cfg(test)]
mod tests;
mod timed_surfaces;

use smithay::{
    output::Output,
    reexports::wayland_server::{Client, Resource, protocol::wl_surface::WlSurface},
    wayland::{
        commit_timing::Timestamp,
        compositor::{Barrier, CompositorHandler, add_blocker, add_pre_commit_hook},
        drm_syncobj::DrmSyncPoint,
    },
};
use tracing::warn;

use crate::{
    compositor::Hazel,
    output::refresh_interval,
    surface::commit_barriers::{
        acquire_points::{AcquireWait, AcquireWaits, pending_acquire_point},
        fifo::FifoBarriers,
        timed_surfaces::{TimedSurfaces, has_pending_timestamp, signal_timers_until},
    },
};

#[derive(Default)]
pub struct CommitBarriers {
    pub acquire_waits: AcquireWaits,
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

    pub fn watch_for_acquire_points(surface: &WlSurface) {
        add_pre_commit_hook::<Self, _>(surface, |hazel, _, surface| {
            if let Some(acquire_point) = pending_acquire_point(surface) {
                hazel.delay_commit_until_reached(surface, &acquire_point);
            }
        });
    }

    fn delay_commit_until_reached(&mut self, surface: &WlSurface, acquire_point: &DrmSyncPoint) {
        let Some(client) = surface.client() else { return };
        let reached = Barrier::new(false);
        let awaited = reached.clone();
        let point_watch = acquire_point.generate_blocker().map_err(|e| e.to_string()).and_then(|(_, source)| {
            self.compositor
                .loop_handle
                .insert_source(source, move |(), (), hazel: &mut Self| {
                    hazel.finish_acquire_wait(&awaited);
                    Ok(())
                })
                .map_err(|e| e.to_string())
        });
        match point_watch {
            Ok(point_watch) => {
                add_blocker(surface, reached.clone());
                self.commit_barriers.acquire_waits.add(AcquireWait { surface: surface.clone(), client, reached, point_watch });
            }
            Err(e) => warn!("Showing a buffer without waiting for its acquire point: {e}"),
        }
    }

    fn finish_acquire_wait(&mut self, reached: &Barrier) {
        if let Some(wait) = self.commit_barriers.acquire_waits.take(reached) {
            self.apply_commit_held_by(&wait);
        }
    }

    // smithay makes a synchronized subsurface's commit part of its parent's, and drops that only once every surface in it is gone.
    pub fn end_acquire_waits_of_destroyed_surfaces(&mut self) {
        for wait in self.commit_barriers.acquire_waits.take_of_destroyed_surfaces() {
            self.compositor.loop_handle.remove(wait.point_watch);
            self.apply_commit_held_by(&wait);
        }
    }

    fn apply_commit_held_by(&mut self, wait: &AcquireWait) {
        wait.reached.signal();
        self.apply_unblocked_commits(&wait.client);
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
        let display_handle = self.display_handle.clone();
        self.client_compositor_state(client).blocker_cleared(self, &display_handle);
    }
}
