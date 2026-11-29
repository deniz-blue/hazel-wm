use crate::lua::api::unknown_fields::add_unknown_field_errors;
use mlua::{FromLua, IntoLua, UserData, Value};

use crate::{
    core::{GlobalHazel, focus::FocusTarget},
    impl_lua_event_handler, impl_lua_event_source,
    lua::{
        api::{
            utils::LuaPoint, wm_input_seats::SeatList, wm_layers::Layer as LuaLayer,
            wm_windows::Window as LuaWindow,
        },
        event_handler::LuaEventHandler,
    },
    lua_typedef,
};

#[derive(Default)]
pub struct Input {
    pub events: LuaEventHandler,
}

impl_lua_event_source!(Input);

pub struct LuaFocusTarget(pub FocusTarget);

impl IntoLua for LuaFocusTarget {
    fn into_lua(self, lua: &mlua::Lua) -> mlua::Result<Value> {
        match self.0 {
            FocusTarget::Window(window) => LuaWindow(window).into_lua(lua),
            FocusTarget::Layer(layer) => LuaLayer(layer).into_lua(lua),
        }
    }
}

impl FromLua for LuaFocusTarget {
    fn from_lua(value: Value, _: &mlua::Lua) -> mlua::Result<Self> {
        if let Value::UserData(ud) = &value {
            if let Ok(window) = ud.borrow::<LuaWindow>() {
                return Ok(Self(FocusTarget::Window(window.0.clone())));
            }
            if let Ok(layer) = ud.borrow::<LuaLayer>() {
                return Ok(Self(FocusTarget::Layer(layer.0.clone())));
            }
        }
        Err(mlua::Error::FromLuaConversionError {
            from: value.type_name(),
            to: String::from("Window or Layer"),
            message: Some(String::from("expected a window or a layer surface")),
        })
    }
}

impl UserData for Input {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("seats", |_, _| Ok(SeatList));
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Input");
        impl_lua_event_handler!(methods, "wm.input", &[
            "key",
            "shortcuts_inhibit_request",
            "pointer_move",
            "pointer_button",
            "pointer_button_forwarded",
            "pointer_scroll",
            "pointer_constraint",
            "pointer_gesture",
            "new_keyboard",
            "new_pointer",
        ]);

        methods.add_method("target_under", |_, _, point: LuaPoint<f64, _>| {
            GlobalHazel::try_with(|hazel| {
                Ok(hazel.compositor.target_under(point.0).map(LuaFocusTarget))
            })
        });
    }
}

lua_typedef!(Input => Input {
    let seats: SeatList;
    use key => KeyEvent;
    use shortcuts_inhibit_request => ShortcutsInhibitor;
    use pointer_move => PointerMoveEvent;
    use pointer_button => PointerButtonEvent;
    use pointer_button_forwarded => PointerButtonEvent;
    use pointer_scroll => PointerScrollEvent;
    use pointer_constraint => PointerConstraint;
    use pointer_gesture => PointerGestureEvent;
    use new_keyboard => Keyboard;
    use new_pointer => Pointer;
    fn target_under(point: Point) -> Option<FocusTarget>;
});
