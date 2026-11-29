use crate::lua::api::unknown_fields::add_unknown_field_errors;
use mlua::UserData;
use smithay::input::pointer::PointerHandle;

use crate::{
    core::Hazel,
    lua::{
        api::{wm_input_pointer::Pointer as LuaPointer, wm_windows::Window as LuaWindow},
        typedefs::typed_registration::TypedFields,
    },
};

#[derive(Clone)]
pub struct WindowDragRequest {
    pub window: LuaWindow,
    pub pointer: PointerHandle<Hazel>,
    pub edges: Option<&'static str>,
}

impl UserData for WindowDragRequest {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("window: Window", |_, this| Ok(this.window.clone()));
        fields.add_typed_field("pointer: Pointer", |_, this| Ok(LuaPointer(this.pointer.clone())));
        fields.add_typed_field("edges: ResizeEdges? # nil for a move", |_, this| Ok(this.edges));
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "WindowDragRequest");
    }
}
