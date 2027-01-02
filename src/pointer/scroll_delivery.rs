use std::error::Error as StdError;

use smithay::{
    backend::input::{Axis, Device, Event, InputBackend, InputTime, PointerAxisEvent},
    input::pointer::PointerHandle,
};

use crate::{
    compositor::Hazel,
    lua::conversions::LuaErrorExt,
    pointer::{lua::PointerScrollEvent, scroll::Scroll},
};

impl Hazel {
    pub fn on_pointer_axis<B: InputBackend>(&mut self, event: &B::PointerAxisEvent) -> std::result::Result<(), Box<dyn StdError>> {
        let device_id = event.device().id();

        let Some((_, pointer)) = self.compositor.get_pointer_handle(&device_id) else {
            return Ok(());
        };

        let scroll = Scroll {
            source: event.source(),
            horizontal: event.amount(Axis::Horizontal),
            vertical: event.amount(Axis::Vertical),
            horizontal_v120: event.amount_v120(Axis::Horizontal),
            vertical_v120: event.amount_v120(Axis::Vertical),
        };
        self.send_scroll(&pointer, Some(device_id), scroll, event.time())
    }

    pub fn send_scroll(
        &mut self,
        pointer: &PointerHandle<Self>,
        device: Option<String>,
        scroll: Scroll,
        time: InputTime,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        self.notify_idle_activity();
        let event = PointerScrollEvent { common: self.compositor.pointer_event_common(pointer, device), scroll, pointer: pointer.clone() };
        let over = self.compositor.drawables_under(pointer.current_location());
        Self::deliver_to_drawables(PointerScrollEvent::EVENT_NAME, &over, &event, &event.common.default_action)?;
        self.wm().input.events.emit(PointerScrollEvent::EVENT_NAME, event.clone()).into_box()?;
        if !event.common.default_action.is_prevented() {
            pointer.axis(self, scroll.axis_frame(time));
            pointer.frame(self);
        }
        Ok(())
    }
}
