mod names;
mod sleep_watch;
#[cfg(test)]
mod tests;

use std::{
    cell::RefCell,
    cmp::Reverse,
    fmt::{self, Display, Formatter},
    time::{Duration, Instant},
};

use smithay::output::Output;
use tracing::warn;

pub use names::{Wakeup, Work};
pub use sleep_watch::watch_event_loop_sleep;

use crate::compositor::event_loop::LONGEST_WAIT_FOR_EVENTS;

pub const STALL_THRESHOLD: Duration = Duration::from_millis(100);
const SHORTEST_LISTED_WORK: Duration = Duration::from_millis(1);
const MOST_LISTED_WORK: usize = 3;

thread_local! {
    static RECORD: RefCell<StallRecord> = RefCell::default();
}

struct FinishedWork {
    name: String,
    took: Duration,
}

#[derive(Default)]
struct StallRecord {
    waiting_since: Option<Instant>,
    turn_started: Option<Instant>,
    finished: Vec<FinishedWork>,
    time_already_warned_about: Duration,
    open_works_hiding_inner_warnings: u32,
}

#[derive(Default)]
struct WorkStart {
    enclosing_time_already_warned_about: Duration,
    finished_before: usize,
}

impl StallRecord {
    fn begin_work(&mut self, work: Work) -> WorkStart {
        self.open_works_hiding_inner_warnings += u32::from(work.hides_inner_warnings());
        WorkStart { enclosing_time_already_warned_about: std::mem::take(&mut self.time_already_warned_about), finished_before: self.finished.len() }
    }

    fn finish_work(&mut self, start: &WorkStart, work: Work, took: Duration) {
        self.open_works_hiding_inner_warnings -= u32::from(work.hides_inner_warnings());
        if self.open_works_hiding_inner_warnings == 0 && took.saturating_sub(self.time_already_warned_about) > STALL_THRESHOLD {
            let inside = &mut self.finished[start.finished_before..];
            inside.sort_by_key(|finished| Reverse(finished.took));
            warn!("stall: {work} took {} ms{}", took.as_millis(), SlowestInside(inside));
            self.time_already_warned_about = took;
        }
        self.time_already_warned_about += start.enclosing_time_already_warned_about;
        if took >= SHORTEST_LISTED_WORK {
            self.finished.push(FinishedWork { name: work.to_string(), took });
        }
    }

    fn wake_up(&mut self) {
        let Some(waiting_since) = self.waiting_since.take() else { return };
        warn_if_late(Wakeup::EventLoop, waiting_since.elapsed().saturating_sub(LONGEST_WAIT_FOR_EVENTS));
        self.turn_started = Some(Instant::now());
        self.finished.clear();
        self.time_already_warned_about = Duration::ZERO;
    }

    fn end_turn(&mut self) {
        if let Some(started) = self.turn_started.take() {
            self.finish_work(&WorkStart::default(), Work::EventLoopTurn, started.elapsed());
        }
        self.waiting_since = Some(Instant::now());
    }
}

struct SlowestInside<'a>(&'a [FinishedWork]);

impl Display for SlowestInside<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for (index, finished) in self.0.iter().take(MOST_LISTED_WORK).enumerate() {
            let separator = if index == 0 { ", slowest inside: " } else { ", " };
            write!(f, "{separator}{} {} ms", finished.name, finished.took.as_millis())?;
        }
        Ok(())
    }
}

pub fn warn_if_slow<T>(work: Work, run: impl FnOnce() -> T) -> T {
    let start = RECORD.with_borrow_mut(|record| record.begin_work(work));
    let started = Instant::now();
    let result = run();
    RECORD.with_borrow_mut(|record| record.finish_work(&start, work, started.elapsed()));
    result
}

pub fn warn_if_late(wakeup: Wakeup, lateness: Duration) {
    if lateness > STALL_THRESHOLD {
        warn!("stall: {wakeup} handled {} ms late", lateness.as_millis());
    }
}

pub fn warn_if_vblank_late(output: &Output, lateness: Duration, since_kernel_stamp: Duration) {
    if lateness > STALL_THRESHOLD {
        let wakeup = Wakeup::Vblank(output);
        warn!("stall: {wakeup} handled {} ms late, {} ms after the kernel stamped it", lateness.as_millis(), since_kernel_stamp.as_millis());
    }
}

pub fn end_turn() {
    RECORD.with_borrow_mut(StallRecord::end_turn);
}
