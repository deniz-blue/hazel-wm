use std::time::Instant;

#[derive(Debug)]
pub struct FrameSchedule {
    generation: u64,
    queued_at: Option<Instant>,
}

impl FrameSchedule {
    pub const FIRST_GENERATION: u64 = 0;

    pub const fn new() -> Self {
        Self { generation: Self::FIRST_GENERATION, queued_at: None }
    }

    pub const fn generation(&self) -> u64 {
        self.generation
    }

    pub const fn is_current(&self, generation: u64) -> bool {
        self.generation == generation
    }

    pub const fn has_queued_frame(&self) -> bool {
        self.queued_at.is_some()
    }

    pub fn restart(&mut self) -> u64 {
        self.generation += 1;
        self.queued_at = None;
        self.generation
    }

    pub fn frame_queued(&mut self, at: Instant) {
        self.queued_at = Some(at);
    }

    pub fn frame_flipped(&mut self) -> Option<FlippedFrame> {
        let queued_at = self.queued_at.take()?;
        Some(FlippedFrame { queued_at, next_generation: self.generation })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct FlippedFrame {
    pub queued_at: Instant,
    pub next_generation: u64,
}

#[cfg(test)]
mod tests {
    use super::FrameSchedule;
    use std::time::Instant;

    #[test]
    fn a_flipped_frame_continues_rendering_in_the_generation_it_was_queued_in() {
        let mut schedule = FrameSchedule::new();
        let at = Instant::now();
        schedule.frame_queued(at);
        let flipped = schedule.frame_flipped().expect("flipped");
        assert_eq!((flipped.queued_at, flipped.next_generation), (at, FrameSchedule::FIRST_GENERATION));
        assert!(!schedule.has_queued_frame());
    }

    #[test]
    fn a_vblank_with_no_queued_frame_does_not_continue_rendering() {
        let mut schedule = FrameSchedule::new();
        assert_eq!(schedule.frame_flipped(), None);
    }

    #[test]
    fn restarting_forgets_the_frame_that_was_in_flight() {
        let mut schedule = FrameSchedule::new();
        schedule.frame_queued(Instant::now());
        let restarted = schedule.restart();
        assert!(!schedule.has_queued_frame());
        assert_eq!(schedule.frame_flipped(), None);
        assert!(schedule.is_current(restarted));
    }

    #[test]
    fn restarting_makes_the_rendering_loops_of_earlier_generations_stale() {
        let mut schedule = FrameSchedule::new();
        let before = schedule.generation();
        let after = schedule.restart();
        assert_ne!(before, after);
        assert!(!schedule.is_current(before));
        assert!(schedule.is_current(after));
    }

    #[test]
    fn a_frame_queued_after_a_restart_continues_in_the_new_generation() {
        let mut schedule = FrameSchedule::new();
        let generation = schedule.restart();
        schedule.frame_queued(Instant::now());
        assert_eq!(schedule.frame_flipped().map(|flipped| flipped.next_generation), Some(generation));
    }
}
