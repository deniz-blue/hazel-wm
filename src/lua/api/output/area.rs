use mlua::Value;

use super::Output;
use crate::{
    animation::{
        animated::Animated,
        lua::{LuaAnimated, values::animated_from_lua},
        value::ValueKind,
    },
    core::{
        GlobalHazel,
        output::area::{logical_output_size, output_area_animation},
    },
    lua::{
        api::{field_setter::add_field_setter, geometry::LuaSize},
        typedefs::typed_registration::TypedFields,
    },
};

pub(super) fn add_area_fields<F: mlua::prelude::LuaUserDataFields<Output>>(fields: &mut F) {
    fields.add_typed_field("area: AnimatedOr<Rect> # nil once the output is gone or ignored", |_, this| this.area());
    add_field_setter(fields, "area", |_, this, value: Value| this.set_area(animated_from_lua(&value, Some(ValueKind::Rect))?));
    fields.add_typed_field("size: Size # nil once the output is gone", |_, this| Ok(this.size()));
}

impl Output {
    pub(super) fn area(&self) -> mlua::Result<Option<LuaAnimated>> {
        let Some(output) = self.0.upgrade() else {
            return Ok(None);
        };
        GlobalHazel::with(|hazel| hazel.compositor.space.output_geometry(&output).and_then(|_| output_area_animation(&output)).map(LuaAnimated))
    }

    pub(super) fn size(&self) -> Option<LuaSize> {
        logical_output_size(&self.0.upgrade()?).map(LuaSize::of)
    }

    pub(super) fn set_area(&self, area: Animated) -> mlua::Result<()> {
        let Some(output) = self.0.upgrade() else {
            return Ok(());
        };
        GlobalHazel::try_with(|hazel| hazel.assign_output_area(&output, area).map_err(mlua::Error::external))
    }
}
