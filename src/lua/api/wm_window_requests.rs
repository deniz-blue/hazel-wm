use crate::lua::api::metamethods::add_text_metamethods;
use crate::lua::api::unknown_fields::add_unknown_field_errors;
use mlua::UserData;
use smithay::{input::pointer::PointerHandle, reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge};

use crate::{
    core::{Hazel, window_drag::resize_edge_name},
    lua::{
        api::{wm_input_events::PreventableDefault, wm_input_pointer::Pointer as LuaPointer, wm_windows::Window as LuaWindow},
        typedefs::typed_registration::{TypedFields, TypedMethods},
    },
};

#[derive(Clone)]
pub struct WindowDragRequest {
    pub window: LuaWindow,
    pub pointer: PointerHandle<Hazel>,
    pub edges: Option<ResizeEdge>,
    pub default_action: PreventableDefault,
}

impl WindowDragRequest {
    pub fn new(window: LuaWindow, pointer: PointerHandle<Hazel>, edges: Option<ResizeEdge>) -> Self {
        Self { window, pointer, edges, default_action: PreventableDefault::default() }
    }
}

impl UserData for WindowDragRequest {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("window: Window", |_, this| Ok(this.window.clone()));
        fields.add_typed_field("pointer: Pointer", |_, this| Ok(LuaPointer(this.pointer.clone())));
        fields.add_typed_field("edges: ResizeEdges? # nil for a move", |_, this| Ok(this.edges.map(resize_edge_name)));
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "WindowDragRequest");
        add_text_metamethods(methods, |_, this| Ok(this.window.text_with_kind("WindowDragRequest")));
        methods.add_typed_method("prevent_default() # Hazel does not move or resize the window itself", |_, this, ()| {
            this.default_action.prevent();
            Ok(())
        });
    }
}
