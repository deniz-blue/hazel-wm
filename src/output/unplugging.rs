#[cfg(test)]
mod tests;

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use smithay::{
    output::{Mode, Output},
    reexports::calloop::{
        RegistrationToken,
        timer::{TimeoutAction, Timer},
    },
};
use tracing::{error, warn};

use crate::compositor::{Hazel, state::HazelCompositor};

const DEFAULT_DISCONNECT_DELAY: Duration = Duration::from_secs(1);

struct ScreenEdid(Option<Vec<u8>>);

#[derive(Clone, Copy)]
enum Removal {
    NotScheduled,
    AfterDelay(RegistrationToken),
    AfterProbeResults(u32),
    Underway,
}

#[derive(Clone, Copy)]
struct Absence {
    noticed_at: Instant,
    wait_started_at: Instant,
    mode_when_unplugged: Option<Mode>,
    removal: Removal,
}

struct Unplugging {
    disconnect_delay: Cell<Duration>,
    absence: Cell<Option<Absence>>,
}

impl Default for Unplugging {
    fn default() -> Self {
        Self { disconnect_delay: Cell::new(DEFAULT_DISCONNECT_DELAY), absence: Cell::new(None) }
    }
}

fn unplugging(output: &Output) -> &Unplugging {
    output.user_data().get_or_insert(Unplugging::default)
}

pub fn disconnect_delay(output: &Output) -> Duration {
    unplugging(output).disconnect_delay.get()
}

pub fn is_output_unplugged(output: &Output) -> bool {
    unplugging(output).absence.get().is_some()
}

pub fn remember_screen_edid(output: &Output, edid: Option<Vec<u8>>) {
    output.user_data().insert_if_missing(|| ScreenEdid(edid));
}

fn screen_edid(output: &Output) -> Option<&[u8]> {
    output.user_data().get::<ScreenEdid>()?.0.as_deref()
}

impl HazelCompositor {
    pub fn unplugged_output_showing(&self, connector: &str, edid: Option<&[u8]>) -> Option<Output> {
        let edid = edid?;
        self.all_outputs.iter().find(|output| is_output_unplugged(output) && output.name() == connector && screen_edid(output) == Some(edid)).cloned()
    }
}

impl Hazel {
    pub fn unplug_output(&mut self, output: &Output, noticed_at: Instant) {
        let delay = disconnect_delay(output);
        if delay.is_zero() {
            warn!("Output {} left", output.name());
            self.unregister_output(output);
            return;
        }
        warn!("Output {} left, to be removed in {} ms unless it comes back", output.name(), delay.as_millis());
        let absence = Absence { noticed_at, wait_started_at: Instant::now(), mode_when_unplugged: output.current_mode(), removal: Removal::NotScheduled };
        unplugging(output).absence.set(Some(absence));
        self.schedule_removal_of_unplugged(output);
        self.confirm_lock_when_covered();
    }

    pub fn plug_in_output(&mut self, output: &Output, noticed_at: Instant) {
        if is_output_unplugged(output) {
            self.take_back_unplugged_output(output, noticed_at);
            return;
        }
        let replaced: Vec<Output> =
            self.compositor.all_outputs.iter().filter(|known| is_output_unplugged(known) && known.name() == output.name()).cloned().collect();
        for old in replaced {
            warn!("Output {} is given up, its connector has a different screen now", old.name());
            self.unregister_output(&old);
        }
        self.add_output(output);
    }

    pub fn set_disconnect_delay(&mut self, output: &Output, delay: Duration) {
        unplugging(output).disconnect_delay.set(delay);
        self.schedule_removal_of_unplugged(output);
    }

    pub fn mark_removal_underway(&mut self, output: &Output) {
        let Some(absence) = unplugging(output).absence.get() else { return };
        self.stop_removal_timer(absence);
        unplugging(output).absence.set(Some(Absence { removal: Removal::Underway, ..absence }));
    }

    pub fn recheck_overdue_outputs(&mut self, probe_results_arrived: u32, is_concerned: impl Fn(&Output) -> bool) {
        for output in self.compositor.all_outputs.clone() {
            let Some(Absence { removal: Removal::AfterProbeResults(awaited), .. }) = unplugging(&output).absence.get() else { continue };
            if !is_concerned(&output) {
                continue;
            }
            let still_awaited = awaited.saturating_sub(probe_results_arrived).min(self.backend.probe_results_to_wait_for(&output));
            self.remove_unless_probes_are_awaited(&output, still_awaited);
        }
    }

    fn take_back_unplugged_output(&mut self, output: &Output, noticed_at: Instant) {
        let Some(absence) = unplugging(output).absence.take() else { return };
        self.stop_removal_timer(absence);
        warn!("Output {} came back after {} ms", output.name(), noticed_at.saturating_duration_since(absence.noticed_at).as_millis());
        if output.current_mode() != absence.mode_when_unplugged {
            self.output_geometry_changed(output);
        }
        self.set_gamma_on_replugged_output(output);
    }

    fn stop_removal_timer(&self, absence: Absence) {
        if let Removal::AfterDelay(timer) = absence.removal {
            self.compositor.loop_handle.remove(timer);
        }
    }

    fn schedule_removal_of_unplugged(&mut self, output: &Output) {
        let Some(absence) = unplugging(output).absence.get() else { return };
        if matches!(absence.removal, Removal::Underway) {
            return;
        }
        self.stop_removal_timer(absence);
        let time_left = disconnect_delay(output).saturating_sub(absence.wait_started_at.elapsed());
        let unplugged = output.clone();
        let inserted = self.compositor.loop_handle.insert_source(Timer::from_duration(time_left), move |_, (), hazel: &mut Self| {
            let awaited = hazel.backend.probe_results_to_wait_for(&unplugged);
            hazel.remove_unless_probes_are_awaited(&unplugged, awaited);
            TimeoutAction::Drop
        });
        match inserted {
            Ok(timer) => unplugging(output).absence.set(Some(Absence { removal: Removal::AfterDelay(timer), ..absence })),
            Err(e) => {
                error!("Could not wait for {} to come back: {e}", output.name());
                self.unregister_output(output);
            }
        }
    }

    fn remove_unless_probes_are_awaited(&mut self, output: &Output, awaited: u32) {
        let Some(absence) = unplugging(output).absence.get() else { return };
        let removal = if awaited > 0 { Removal::AfterProbeResults(awaited) } else { Removal::NotScheduled };
        unplugging(output).absence.set(Some(Absence { removal, ..absence }));
        if awaited == 0 {
            warn!("Output {} is given up, gone for {} ms", output.name(), absence.noticed_at.elapsed().as_millis());
            self.unregister_output(output);
        }
    }
}
