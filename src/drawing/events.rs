use std::fmt;

use crate::lua::{event_handler::LuaEventHandler, event_list::EventList};

pub const DRAWABLE_EVENTS: EventList = EventList::only(&[
    "pointer_enter(event: PointerMoveEvent, drawable: Drawable)",
    "pointer_leave(event: PointerMoveEvent, drawable: Drawable)",
    "pointer_move(event: PointerMoveEvent, drawable: Drawable)",
    "pointer_button(event: PointerButtonEvent, drawable: Drawable)",
    "pointer_scroll(event: PointerScrollEvent, drawable: Drawable)",
    "touch_down(event: TouchEvent, drawable: Drawable)",
    "touch_move(event: TouchEvent, drawable: Drawable)",
    "touch_up(event: TouchEvent, drawable: Drawable)",
    "touch_cancel(event: TouchEvent, drawable: Drawable)",
]);

#[derive(Clone)]
pub struct DrawableEvents(pub LuaEventHandler);

impl Default for DrawableEvents {
    fn default() -> Self {
        Self(LuaEventHandler::new("a Drawable"))
    }
}

impl fmt::Debug for DrawableEvents {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("DrawableEvents")
    }
}
