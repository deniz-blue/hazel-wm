use mlua::{Table, UserData};
use smithay::input::pointer::PointerHandle;

use crate::{
    core::{
        Hazel,
        input::gestures::{Gesture, GestureKind, GesturePhase},
    },
    lua::{
        api::{
            geometry::LuaPoint,
            input::{
                events::{InputEvent, InputEventCommon, add_input_event_fields, add_input_event_methods},
                pointer::Pointer as LuaPointer,
            },
            named_values::{name_of, names, value_named},
        },
        typedefs::typed_registration::TypedFields,
    },
};

pub const GESTURE_KINDS: [(&str, GestureKind); 3] = [("swipe", GestureKind::Swipe), ("pinch", GestureKind::Pinch), ("hold", GestureKind::Hold)];
pub const GESTURE_PHASES: [(&str, GesturePhase); 3] = [("begin", GesturePhase::Begin), ("update", GesturePhase::Update), ("end", GesturePhase::End)];

fn parse<T: Copy>(table: &[(&'static str, T)], what: &str, name: &str) -> mlua::Result<T> {
    value_named(table, name).ok_or_else(|| {
        let names: Vec<_> = names(table).collect();
        mlua::Error::external(format!("unknown gesture {what} {name:?}, expected one of {}", names.join(", ")))
    })
}

pub fn parse_gesture(kind: &str, phase: &str, options: Option<Table>) -> mlua::Result<Gesture> {
    let mut gesture = Gesture::new(parse(&GESTURE_KINDS, "kind", kind)?, parse(&GESTURE_PHASES, "phase", phase)?);
    if let Some(options) = options {
        gesture.fingers = options.get::<Option<u32>>("fingers")?.unwrap_or(gesture.fingers);
        if let Some(delta) = options.get::<Option<LuaPoint>>("delta")? {
            gesture.delta = delta.0;
        }
        gesture.scale = options.get::<Option<f64>>("scale")?.unwrap_or(gesture.scale);
        gesture.rotation = options.get::<Option<f64>>("rotation")?.unwrap_or(gesture.rotation);
        gesture.cancelled = options.get::<Option<bool>>("cancelled")?.unwrap_or_default();
    }
    Ok(gesture)
}

#[derive(Clone)]
pub struct PointerGestureEvent {
    pub common: InputEventCommon,
    gesture: Gesture,
    pointer: PointerHandle<Hazel>,
}

impl PointerGestureEvent {
    pub const fn new(gesture: Gesture, pointer: PointerHandle<Hazel>, common: InputEventCommon) -> Self {
        Self { common, gesture, pointer }
    }

    pub const EVENT_NAME: &str = "pointer_gesture";
}

impl InputEvent for PointerGestureEvent {
    const TYPE_NAME: &'static str = "PointerGestureEvent";

    fn common(&self) -> &InputEventCommon {
        &self.common
    }

    fn summary(&self) -> String {
        format!("{} {}", name_of(&GESTURE_KINDS, self.gesture.kind).unwrap_or_default(), name_of(&GESTURE_PHASES, self.gesture.phase).unwrap_or_default())
    }
}

impl UserData for PointerGestureEvent {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("kind: GestureKind", |_, this| Ok(name_of(&GESTURE_KINDS, this.gesture.kind)));
        fields.add_typed_field("phase: GesturePhase", |_, this| Ok(name_of(&GESTURE_PHASES, this.gesture.phase)));
        fields.add_typed_field("fingers: integer", |_, this| Ok(this.gesture.fingers));
        fields.add_typed_field("delta: Point", |_, this| Ok(LuaPoint(this.gesture.delta)));
        fields.add_typed_field("scale: number", |_, this| Ok(this.gesture.scale));
        fields.add_typed_field("rotation: number", |_, this| Ok(this.gesture.rotation));
        fields.add_typed_field("cancelled: boolean", |_, this| Ok(this.gesture.cancelled));
        fields.add_typed_field("pointer: Pointer", |_, this| Ok(LuaPointer(this.pointer.clone())));
        add_input_event_fields(fields);
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_input_event_methods(methods);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_phases_are_matched_by_name() {
        let gesture = parse_gesture("pinch", "update", None).unwrap();
        assert_eq!((gesture.kind, gesture.phase), (GestureKind::Pinch, GesturePhase::Update));
        let message = parse_gesture("tap", "begin", None).err().unwrap().to_string();
        assert!(message.contains("swipe, pinch, hold"), "{message}");
    }
}
