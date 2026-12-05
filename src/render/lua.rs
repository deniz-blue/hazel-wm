use mlua::{IntoLua, Value};

use crate::{
    animation::lua::LuaAnimated,
    compositor::{GlobalHazel, state::HazelCompositor},
    drawing::lua::drawable_fields::colour_or_animated,
    lua::{
        typedefs::{signature::signature_name, typed_registration::TypedFields},
        userdata::field_setter::add_field_setter,
    },
    render::backdrop::Backdrop,
};

pub fn add_backdrop_color_field<T: mlua::UserData + 'static, F: mlua::UserDataFields<T>>(
    fields: &mut F,
    signature: &'static str,
    backdrop: fn(&mut HazelCompositor) -> &mut Backdrop,
) {
    let name = signature_name(signature);
    fields
        .add_typed_field(signature, move |lua, _| GlobalHazel::try_with(|hazel| LuaAnimated(backdrop(&mut hazel.compositor).color.animation()).into_lua(lua)));
    add_field_setter(fields, name, move |_, _, value: Value| {
        GlobalHazel::try_with(|hazel| {
            let now_ms = hazel.compositor.frame_clock.now_ms();
            let backdrop = backdrop(&mut hazel.compositor);
            backdrop.color = colour_or_animated(Some(&backdrop.color), &value, name, now_ms)?;
            Ok(())
        })
    });
}
