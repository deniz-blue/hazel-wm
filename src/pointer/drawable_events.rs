use std::error::Error as StdError;

use mlua::IntoLua;
use smithay::{
    input::pointer::PointerHandle,
    utils::{Logical, Point},
};

use crate::{
    compositor::Hazel,
    drawing::{lua::drawables::AnyDrawable, store::SharedDrawable},
    input::lua::events::PreventableDefault,
    lua::conversions::LuaErrorExt,
    pointer::lua::PointerMoveEvent,
};

type Delivered = std::result::Result<Vec<SharedDrawable>, Box<dyn StdError>>;

fn has_listener(drawable: &SharedDrawable, event_name: &str) -> bool {
    drawable.borrow().placement().events.0.has_listeners(event_name)
}

fn is_among(drawables: &[SharedDrawable], wanted: &SharedDrawable) -> bool {
    drawables.iter().any(|drawable| std::rc::Rc::ptr_eq(drawable, wanted))
}

impl Hazel {
    pub(super) fn deliver_to_drawables<E>(event_name: &str, targets: &[SharedDrawable], event: &E, default_action: &PreventableDefault) -> Delivered
    where
        E: Clone + IntoLua + 'static,
    {
        let mut received = vec![];
        for target in targets {
            if default_action.is_prevented() {
                break;
            }
            if !has_listener(target, event_name) {
                continue;
            }
            let events = target.borrow().placement().events.0.clone();
            events.emit(event_name, (event.clone(), AnyDrawable(target.clone()))).into_box()?;
            received.push(target.clone());
        }
        Ok(received)
    }

    pub(super) fn update_drawable_hover(
        &mut self,
        pointer: &PointerHandle<Self>,
        position: Point<f64, Logical>,
        moved: &PointerMoveEvent,
    ) -> std::result::Result<(), Box<dyn StdError>> {
        let hovering: Vec<SharedDrawable> = self
            .compositor
            .drawables_under(position)
            .into_iter()
            .filter(|drawable| has_listener(drawable, "pointer_enter") || has_listener(drawable, "pointer_leave"))
            .collect();
        let previous = std::mem::replace(&mut self.compositor.pointers.entry(pointer.clone()).or_default().hovered, hovering.clone());
        let leaving: Vec<SharedDrawable> = previous.iter().filter(|drawable| !is_among(&hovering, drawable)).cloned().collect();
        let entering: Vec<SharedDrawable> = hovering.iter().filter(|drawable| !is_among(&previous, drawable)).cloned().collect();
        let event = PointerMoveEvent { common: moved.common.with_new_default_action(), position, ..moved.clone() };
        for (name, drawables) in [("pointer_leave", leaving), ("pointer_enter", entering)] {
            for drawable in drawables.iter().filter(|drawable| has_listener(drawable, name)) {
                let events = drawable.borrow().placement().events.0.clone();
                events.emit(name, (event.clone(), AnyDrawable(drawable.clone()))).into_box()?;
            }
        }
        Ok(())
    }

    pub fn update_hover_of_every_pointer(&mut self) -> std::result::Result<(), Box<dyn StdError>> {
        let pointers: Vec<PointerHandle<Self>> = self.compositor.pointers.keys().cloned().collect();
        for pointer in pointers {
            let position = pointer.current_location();
            let utime = self.compositor.presentation_clock.now().as_micros();
            let still = self.compositor.pointer_move_event(&pointer, None, position, None, utime);
            self.update_drawable_hover(&pointer, position, &still)?;
        }
        Ok(())
    }
}
