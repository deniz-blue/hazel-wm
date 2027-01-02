use mlua::UserData;
use smithay::{input::Seat, reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge};

use crate::{
    compositor::Hazel,
    input::lua::{events::PreventableDefault, seats::Seat as LuaSeat},
    lua::{
        typedefs::typed_registration::{TypedFields, TypedMethods},
        userdata::{metamethods::add_text_metamethods, unknown_fields::add_unknown_field_errors},
    },
    pointer::lua::Pointer as LuaPointer,
    window::{
        drag::{DraggedBy, resize_edge_name},
        lua::Window as LuaWindow,
    },
};

#[derive(Clone)]
pub struct WindowDragRequest {
    window: LuaWindow,
    seat: Seat<Hazel>,
    dragged_by: DraggedBy,
    edges: Option<ResizeEdge>,
    pub default_action: PreventableDefault,
}

impl WindowDragRequest {
    pub fn new(window: LuaWindow, seat: Seat<Hazel>, dragged_by: DraggedBy, edges: Option<ResizeEdge>) -> Self {
        Self { window, seat, dragged_by, edges, default_action: PreventableDefault::default() }
    }
}

impl UserData for WindowDragRequest {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("window: Window", |_, this| Ok(this.window.clone()));
        fields.add_typed_field("seat: Seat", |_, this| Ok(LuaSeat(this.seat.clone())));
        fields.add_typed_field("pointer: Pointer? # nil when a finger started it", |_, this| {
            Ok(match &this.dragged_by {
                DraggedBy::Pointer(pointer) => Some(LuaPointer(pointer.clone())),
                DraggedBy::Finger { .. } => None,
            })
        });
        fields.add_typed_field("finger: integer? # the finger that started it, as in touch events", |_, this| {
            Ok(match this.dragged_by {
                DraggedBy::Finger { finger, .. } => Some(finger),
                DraggedBy::Pointer(_) => None,
            })
        });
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
