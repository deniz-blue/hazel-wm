use std::sync::atomic::{AtomicU64, Ordering};

static CHANGES: AtomicU64 = AtomicU64::new(0);

pub fn note_change() {
    CHANGES.fetch_add(1, Ordering::Relaxed);
}

pub fn changes_so_far() -> u64 {
    CHANGES.load(Ordering::Relaxed)
}
