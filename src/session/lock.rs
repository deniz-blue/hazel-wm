use std::time::{Duration, Instant};

use smithay::{
    output::Output,
    reexports::{
        wayland_protocols::ext::session_lock::v1::server::ext_session_lock_v1::ExtSessionLockV1,
        wayland_server::{Resource, protocol::wl_surface::WlSurface},
    },
    utils::{Logical, Point, Size},
    wayland::session_lock::{LockSurface, SessionLocker},
};

use crate::{output::view::OutputView, render::backdrop::Backdrop};

// ext-session-lock-v1 requires a time limit on waiting for lock surfaces before `locked` is sent.
pub const LOCK_SURFACE_WAIT: Duration = Duration::from_secs(1);

fn request_size(surface: &LockSurface, size: Size<i32, Logical>) {
    surface.with_pending_state(|state| state.size = Some((size.w.unsigned_abs(), size.h.unsigned_abs()).into()));
}

#[derive(Default)]
enum LockPhase {
    #[default]
    Unlocked,
    Locking {
        locker: SessionLocker,
        since: Instant,
        replaces_a_dead_locker: bool,
    },
    Locked(ExtSessionLockV1),
}

pub struct SessionLock {
    phase: LockPhase,
    surfaces: Vec<(LockSurface, Output)>,
    pub backdrop: Backdrop,
}

impl Default for SessionLock {
    fn default() -> Self {
        Self { phase: LockPhase::default(), surfaces: vec![], backdrop: Backdrop::new([0.0, 0.0, 0.0, 1.0]) }
    }
}

impl SessionLock {
    pub const fn phase_name(&self) -> &'static str {
        match self.phase {
            LockPhase::Unlocked => "unlocked",
            LockPhase::Locking { .. } => "locking",
            LockPhase::Locked(_) => "locked",
        }
    }

    pub fn live_surfaces(&self) -> impl Iterator<Item = &(LockSurface, Output)> {
        self.surfaces.iter().filter(|(surface, _)| surface.alive())
    }

    pub const fn is_active(&self) -> bool {
        !matches!(self.phase, LockPhase::Unlocked)
    }

    pub fn is_orphaned(&self) -> bool {
        match &self.phase {
            LockPhase::Unlocked => false,
            LockPhase::Locking { locker, .. } => !locker.ext_session_lock().is_alive(),
            LockPhase::Locked(lock) => !lock.is_alive(),
        }
    }

    pub fn begin(&mut self, locker: SessionLocker) {
        self.surfaces.clear();
        self.phase = LockPhase::Locking { locker, since: Instant::now(), replaces_a_dead_locker: self.is_active() };
    }

    pub fn abandon(&mut self, lock: &ExtSessionLockV1) -> bool {
        let LockPhase::Locking { locker, replaces_a_dead_locker, .. } = &self.phase else { return false };
        if locker.ext_session_lock() != lock {
            return false;
        }
        if *replaces_a_dead_locker {
            self.phase = LockPhase::Locked(lock.clone());
            self.surfaces.clear();
        } else {
            self.release();
        }
        true
    }

    pub fn add_surface(&mut self, surface: LockSurface, output: Output, size: Option<Size<i32, Logical>>) {
        if let Some(size) = size {
            request_size(&surface, size);
        }
        self.surfaces.push((surface, output));
    }

    pub fn resize_surfaces_on(&self, output: &Output, size: Size<i32, Logical>) {
        for (surface, _) in self.live_surfaces().filter(|(_, on)| on == output) {
            request_size(surface, size);
            surface.send_configure();
        }
    }

    pub fn confirm(&mut self) -> bool {
        match std::mem::take(&mut self.phase) {
            LockPhase::Locking { locker, .. } => {
                let lock = locker.ext_session_lock().clone();
                locker.lock();
                self.phase = LockPhase::Locked(lock);
                true
            }
            other => {
                self.phase = other;
                false
            }
        }
    }

    pub fn release(&mut self) {
        self.phase = LockPhase::Unlocked;
        self.surfaces.clear();
        self.backdrop.forget_outputs();
    }

    pub fn is_waiting_for_surfaces(&self) -> bool {
        matches!(self.phase, LockPhase::Locking { .. }) && !self.is_orphaned()
    }

    pub fn has_waited_long_enough_for_surfaces(&self) -> bool {
        matches!(self.phase, LockPhase::Locking { since, .. } if since.elapsed() >= LOCK_SURFACE_WAIT)
    }

    pub fn surface_on(&self, output: &Output) -> Option<&LockSurface> {
        self.surfaces.iter().find(|(surface, on)| on == output && surface.alive()).map(|(surface, _)| surface)
    }

    pub fn owns_surface(&self, surface: &WlSurface) -> bool {
        self.surfaces.iter().any(|(lock_surface, _)| lock_surface.wl_surface() == surface)
    }

    pub fn focus_surface(&self) -> Option<WlSurface> {
        self.surfaces.iter().find(|(surface, _)| surface.alive()).map(|(surface, _)| surface.wl_surface().clone())
    }

    pub fn surface_at(&self, point: Point<f64, Logical>, view_of: impl Fn(&Output) -> Option<OutputView>) -> Option<(WlSurface, Point<f64, Logical>)> {
        self.surfaces.iter().find_map(|(surface, output)| {
            let view = view_of(output)?;
            (surface.alive() && view.area.contains(point)).then(|| (surface.wl_surface().clone(), point - view.screen_point_of(point)))
        })
    }
}
