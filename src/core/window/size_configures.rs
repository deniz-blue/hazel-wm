use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use smithay::{
    desktop::Window,
    utils::Serial,
    wayland::{
        compositor::with_states,
        shell::xdg::{ToplevelSurface, XdgToplevelSurfaceData},
    },
};

pub const UNANSWERED_SIZE_TIMEOUT: Duration = Duration::from_millis(200);

#[derive(Clone, Copy)]
struct SentSize {
    serial: Serial,
    sent_at: Instant,
}

impl SentSize {
    fn is_in_flight(self, toplevel: &ToplevelSurface) -> bool {
        let committed = toplevel.with_cached_state(|cached| cached.last_acked.as_ref().map(|configure| configure.serial));
        committed.is_none_or(|committed| committed < self.serial) && self.sent_at.elapsed() < UNANSWERED_SIZE_TIMEOUT
    }
}

#[derive(Default)]
struct LastSentSize(Cell<Option<SentSize>>);

fn last_sent_size(window: &Window) -> &Cell<Option<SentSize>> {
    &window.user_data().get_or_insert(LastSentSize::default).0
}

#[derive(Clone, Copy, Default)]
struct UnsentChanges {
    size: bool,
    other_than_size: bool,
}

impl UnsentChanges {
    fn of(toplevel: &ToplevelSurface) -> Self {
        with_states(toplevel.wl_surface(), |states| {
            let attributes = states.data_map.get::<XdgToplevelSurfaceData>()?.lock().ok()?;
            let pending = attributes.server_pending.as_ref()?;
            let mut sent = attributes.current_server_state();
            let size = pending.size != sent.size;
            sent.size = pending.size;
            Some(Self { size, other_than_size: *pending != sent })
        })
        .unwrap_or_default()
    }
}

fn remember_sent_size(window: &Window, serial: Serial) {
    last_sent_size(window).set(Some(SentSize { serial, sent_at: Instant::now() }));
}

pub fn send_initial_configure(window: &Window, toplevel: &ToplevelSurface) {
    let carries_size = UnsentChanges::of(toplevel).size;
    let serial = toplevel.send_configure();
    if carries_size {
        remember_sent_size(window, serial);
    }
}

pub fn send_due_configure(window: &Window, toplevel: &ToplevelSurface) {
    if !toplevel.has_pending_changes() {
        return;
    }
    let unsent = UnsentChanges::of(toplevel);
    let size_must_wait = || last_sent_size(window).get().is_some_and(|sent| sent.is_in_flight(toplevel));
    if unsent.size && !unsent.other_than_size && size_must_wait() {
        return;
    }
    if let Some(serial) = toplevel.send_pending_configure()
        && unsent.size
    {
        remember_sent_size(window, serial);
    }
}
