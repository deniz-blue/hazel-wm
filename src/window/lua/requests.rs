use mlua::UserData;
use smithay::{input::pointer::PointerHandle, reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge};

use crate::{
    compositor::Hazel,
    input::lua::events::PreventableDefault,
    lua::{
        typedefs::typed_registration::{TypedFields, TypedMethods},
        userdata::{metamethods::add_text_metamethods, unknown_fields::add_unknown_field_errors},
    },
    pointer::lua::Pointer as LuaPointer,
    window::{drag::resize_edge_name, lua::Window as LuaWindow},
};

#[derive(Clone)]
pub struct WindowDragRequest {
    window: LuaWindow,
    pointer: PointerHandle<Hazel>,
    edges: Option<ResizeEdge>,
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

#[derive(Clone)]
pub struct WindowBlurRequest {
    window: LuaWindow,
    pub default_action: PreventableDefault,
}

impl WindowBlurRequest {
    pub fn new(window: LuaWindow) -> Self {
        Self { window, default_action: PreventableDefault::default() }
    }
}

impl UserData for WindowBlurRequest {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("window: Window", |_, this| Ok(this.window.clone()));
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "WindowBlurRequest");
        add_text_metamethods(methods, |_, this| Ok(this.window.text_with_kind("WindowBlurRequest")));
        methods.add_typed_method("prevent_default() # Hazel does not blur behind the region this request asks for", |_, this, ()| {
            this.default_action.prevent();
            Ok(())
        });
    }
}
