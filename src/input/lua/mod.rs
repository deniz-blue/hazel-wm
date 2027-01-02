pub mod devices;
pub mod events;
pub mod seats;

use mlua::{FromLua, IntoLua, UserData, Value};

use crate::{
    compositor::GlobalHazel,
    geometry::LuaPoint,
    input::lua::{devices::InputDeviceList, seats::SeatList},
    keyboard::focus::FocusTarget,
    layers::lua::Layer as LuaLayer,
    lua::{
        event_handler::{LuaEventHandler, add_checked_events},
        event_list::EventList,
        typedefs::typed_registration::{TypedFields, TypedMethods},
        userdata::{metamethods::add_text_metamethods, unknown_fields::add_unknown_field_errors},
    },
    window::lua::Window as LuaWindow,
};

const INPUT_EVENTS: EventList = EventList::only(&[
    "key(event: KeyEvent)",
    "shortcuts_inhibit_request(inhibitor: ShortcutsInhibitor)",
    "pointer_move(event: PointerMoveEvent)",
    "pointer_button(event: PointerButtonEvent)",
    "pointer_scroll(event: PointerScrollEvent)",
    "pointer_constraint(constraint: PointerConstraint)",
    "pointer_gesture(event: PointerGestureEvent)",
    "touch_down(event: TouchEvent)",
    "touch_move(event: TouchEvent)",
    "touch_up(event: TouchEvent)",
    "touch_cancel(event: TouchEvent)",
    "new_device(device: InputDevice)",
    "new_pointer(pointer: Pointer)",
    "virtual_device_request(request: VirtualDeviceRequest)",
]);

pub struct Input {
    pub events: LuaEventHandler,
}

impl Default for Input {
    fn default() -> Self {
        Self { events: LuaEventHandler::new("wm.input") }
    }
}

pub struct LuaFocusTarget(pub FocusTarget);

pub enum FocusArgument {
    Target(FocusTarget),
    GoneWindow,
}

impl IntoLua for LuaFocusTarget {
    fn into_lua(self, lua: &mlua::Lua) -> mlua::Result<Value> {
        match self.0 {
            FocusTarget::Window(window) => LuaWindow::new(&window).into_lua(lua),
            FocusTarget::Layer(layer) => LuaLayer(layer).into_lua(lua),
        }
    }
}

impl FromLua for FocusArgument {
    fn from_lua(value: Value, _: &mlua::Lua) -> mlua::Result<Self> {
        if let Value::UserData(ud) = &value {
            if let Ok(window) = ud.borrow::<LuaWindow>() {
                return Ok(window.upgrade().map_or(Self::GoneWindow, |window| Self::Target(FocusTarget::Window(window))));
            }
            if let Ok(layer) = ud.borrow::<LuaLayer>() {
                return Ok(Self::Target(FocusTarget::Layer(layer.0.clone())));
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
        fields.add_typed_field("seats: SeatList", |_, _| Ok(SeatList));
        fields.add_typed_field("devices: InputDeviceList", |_, _| Ok(InputDeviceList));
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Input");
        add_text_metamethods(methods, |_, _| Ok("Input".to_owned()));
        add_checked_events(methods, "wm.input", INPUT_EVENTS, |input: &Self| &input.events);

        methods.add_typed_method("target_under(point: Point): FocusTarget?", |_, _, point: LuaPoint| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.target_under(point.0).map(LuaFocusTarget)))
        });
    }
}
