#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerRepeat {
    Once,
    Repeating,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DueTimer {
    pub id: u64,
    pub repeat: TimerRepeat,
}

#[derive(Debug, Default)]
pub struct TimerSchedule {
    next_id: u64,
    entries: Vec<Entry>,
}

#[derive(Debug)]
struct Entry {
    id: u64,
    due_ms: u64,
    interval_ms: Option<u64>,
}

impl TimerSchedule {
    pub fn add(&mut self, now_ms: u64, delay_ms: u64, repeat: TimerRepeat) -> u64 {
        self.next_id += 1;
        self.entries.push(Entry {
            id: self.next_id,
            due_ms: now_ms.saturating_add(delay_ms),
            interval_ms: (repeat == TimerRepeat::Repeating).then_some(delay_ms.max(1)),
        });
        self.next_id
    }

    pub fn cancel(&mut self, id: u64) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.id != id);
        self.entries.len() != before
    }

    pub fn earliest_due_ms(&self) -> Option<u64> {
        self.entries.iter().map(|entry| entry.due_ms).min()
    }

    pub fn take_due(&mut self, now_ms: u64) -> Vec<DueTimer> {
        let mut due: Vec<&mut Entry> = self.entries.iter_mut().filter(|entry| entry.due_ms <= now_ms).collect();
        due.sort_by_key(|entry| (entry.due_ms, entry.id));
        let fired: Vec<DueTimer> = due
            .into_iter()
            .map(|entry| {
                if let Some(interval) = entry.interval_ms {
                    entry.due_ms = now_ms.saturating_add(interval);
                }
                DueTimer { id: entry.id, repeat: if entry.interval_ms.is_some() { TimerRepeat::Repeating } else { TimerRepeat::Once } }
            })
            .collect();
        self.entries.retain(|entry| entry.interval_ms.is_some() || !fired.iter().any(|f| f.id == entry.id));
        fired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_delay_too_long_to_add_never_fires_and_does_not_overflow() {
        let mut timers = TimerSchedule::default();
        timers.add(1000, u64::MAX, TimerRepeat::Once);
        assert_eq!(timers.take_due(u64::MAX - 1), [] as [DueTimer; 0]);
    }

    #[test]
    fn a_timer_fires_once_when_due() {
        let mut timers = TimerSchedule::default();
        let id = timers.add(100, 50, TimerRepeat::Once);
        assert_eq!(timers.take_due(149), [] as [DueTimer; 0]);
        assert_eq!(timers.take_due(150), [DueTimer { id, repeat: TimerRepeat::Once }]);
        assert_eq!(timers.take_due(1000), [] as [DueTimer; 0]);
    }

    #[test]
    fn a_repeating_timer_is_rescheduled_from_now() {
        let mut timers = TimerSchedule::default();
        let id = timers.add(0, 100, TimerRepeat::Repeating);
        assert_eq!(timers.take_due(100).len(), 1);
        assert_eq!(timers.take_due(150), [] as [DueTimer; 0]);
        assert_eq!(timers.take_due(450), [DueTimer { id, repeat: TimerRepeat::Repeating }]);
    }

    #[test]
    fn cancelled_timers_never_fire() {
        let mut timers = TimerSchedule::default();
        let id = timers.add(0, 10, TimerRepeat::Repeating);
        assert!(timers.cancel(id));
        assert!(!timers.cancel(id));
        assert_eq!(timers.take_due(100), [] as [DueTimer; 0]);
    }

    #[test]
    fn due_timers_fire_in_order_of_their_deadline() {
        let mut timers = TimerSchedule::default();
        let late = timers.add(0, 30, TimerRepeat::Once);
        let early = timers.add(0, 10, TimerRepeat::Once);
        let ids: Vec<u64> = timers.take_due(50).iter().map(|t| t.id).collect();
        assert_eq!(ids, [early, late]);
    }
}
