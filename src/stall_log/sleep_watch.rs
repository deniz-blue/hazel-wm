use std::{convert::Infallible, time::Instant};

use smithay::reexports::calloop::{self, EventIterator, EventSource, LoopHandle, Poll, PostAction, Readiness, Token, TokenFactory};

use super::{RECORD, StallRecord};

struct SleepWatch;

impl EventSource for SleepWatch {
    type Event = ();
    type Metadata = ();
    type Ret = ();
    type Error = Infallible;

    const NEEDS_EXTRA_LIFECYCLE_EVENTS: bool = true;

    fn process_events<F>(&mut self, _: Readiness, _: Token, _: F) -> Result<PostAction, Self::Error>
    where
        F: FnMut(Self::Event, &mut Self::Metadata) -> Self::Ret,
    {
        Ok(PostAction::Continue)
    }

    fn register(&mut self, _: &mut Poll, _: &mut TokenFactory) -> calloop::Result<()> {
        Ok(())
    }

    fn reregister(&mut self, _: &mut Poll, _: &mut TokenFactory) -> calloop::Result<()> {
        Ok(())
    }

    fn unregister(&mut self, _: &mut Poll) -> calloop::Result<()> {
        Ok(())
    }

    fn before_sleep(&mut self) -> calloop::Result<Option<(Readiness, Token)>> {
        RECORD.with_borrow_mut(|record| {
            record.waiting_since.get_or_insert_with(Instant::now);
        });
        Ok(None)
    }

    fn before_handle_events(&mut self, _: EventIterator<'_>) {
        RECORD.with_borrow_mut(StallRecord::wake_up);
    }
}

pub fn watch_event_loop_sleep<Data>(handle: &LoopHandle<'_, Data>) -> calloop::Result<()> {
    handle.insert_source(SleepWatch, |(), (), _| {}).map(drop).map_err(|e| e.error)
}
