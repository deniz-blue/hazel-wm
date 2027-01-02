use mlua::UserData;
use smithay::{
    backend::input::InputTime,
    input::Seat,
    utils::{Logical, Point},
};

use crate::{
    compositor::Hazel,
    geometry::LuaPoint,
    input::lua::{
        events::{InputEvent, InputEventCommon, add_input_event_fields, add_input_event_methods},
        seats::Seat as LuaSeat,
    },
    lua::typedefs::typed_registration::TypedFields,
};

#[derive(Clone)]
pub struct TouchEvent {
    pub common: InputEventCommon,
    pub finger: u64,
    pub position: Point<f64, Logical>,
    pub output_position: Point<f64, Logical>,
    pub time: InputTime,
    pub seat: Seat<Hazel>,
}

impl InputEvent for TouchEvent {
    const TYPE_NAME: &'static str = "TouchEvent";

    fn common(&self) -> &InputEventCommon {
        &self.common
    }

    fn summary(&self) -> String {
        format!("finger {} at {}, {}", self.finger, self.position.x, self.position.y)
    }
}

impl UserData for TouchEvent {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("finger: integer # the same from down to up or cancel, never used again", |_, this| Ok(this.finger));
        fields.add_typed_field("position: Point", |_, this| Ok(LuaPoint(this.position)));
        fields.add_typed_field("output_position: Point", |_, this| Ok(LuaPoint(this.output_position)));
        fields.add_typed_field("time: integer", |_, this| Ok(this.time.millis()));
        fields.add_typed_field("seat: Seat", |_, this| Ok(LuaSeat(this.seat.clone())));
        add_input_event_fields(fields);
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_input_event_methods(methods);
    }
}
