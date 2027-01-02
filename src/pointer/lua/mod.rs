pub mod constraints;
pub mod gestures;
pub mod mouse_button;

use mlua::UserData;
use smithay::{
    backend::input::{AxisSource, ButtonState},
    input::pointer::{ButtonEvent, MotionEvent, PointerHandle, RelativeMotionEvent},
    utils::{Logical, Point, Serial},
};

use crate::{
    animation::{
        lua::{LuaAnimated, values::animated_from_lua},
        value::{Value, ValueKind},
    },
    compositor::{GlobalHazel, Hazel},
    geometry::LuaPoint,
    input::lua::{
        events::{InputEvent, InputEventCommon, add_input_event_fields, add_input_event_methods},
        seats::{Seat as LuaSeat, seat_name_or_none},
    },
    keyboard::lua::press_state_name,
    lua::{
        collections::name_set::{add_set_fields, add_set_methods},
        typedefs::typed_registration::{TypedFields, TypedMethods},
        userdata::{
            metamethods::add_text_metamethods,
            unknown_fields::{add_unknown_field_errors, add_unknown_field_errors_except_setters},
        },
    },
    pointer::{
        cursor::lua::Cursor,
        grab::holds_exclusive_grab,
        lua::{
            gestures::parse_gesture,
            mouse_button::{LuaMouseButton, MOUSE_BUTTON_NAMES},
        },
        scroll::Scroll,
    },
    window::lua::Window as LuaWindow,
};

pub struct Pointer(pub PointerHandle<Hazel>);

impl Pointer {
    fn position(&self) -> mlua::Result<LuaAnimated> {
        GlobalHazel::with(|hazel| {
            let running = hazel.compositor.pointers.get(&self.0).and_then(|state| state.position.animation());
            LuaAnimated::settled_or(running, Value::point(self.0.current_location()))
        })
    }

    fn buttons(&self) -> Result<MouseButtonSet, mlua::Error> {
        GlobalHazel::try_with(|hazel| Ok(MouseButtonSet(hazel.compositor.pointers.get(&self.0).map(|s| s.pressed_buttons.clone()).unwrap_or_default())))
    }

    fn send(&self, button: &LuaMouseButton, states: &[ButtonState]) -> mlua::Result<()> {
        GlobalHazel::try_with(|hazel| {
            for &state in states {
                let utime = hazel.compositor.presentation_clock.now().as_micros();
                hazel.press_pointer_button(&self.0, None, button.0, state, utime).map_err(|e| mlua::Error::external(e.to_string()))?;
            }
            Ok(())
        })
    }
}

fn set_position(_: &mlua::Lua, pointer: &mlua::AnyUserData, value: &mlua::Value) -> mlua::Result<()> {
    let position = animated_from_lua(value, Some(ValueKind::Point))?;
    let pointer = pointer.borrow::<Pointer>()?;
    GlobalHazel::try_with(|hazel| hazel.assign_pointer_position(&pointer.0, position).map_err(|e| mlua::Error::external(e.to_string())))
}

pub struct MouseButtonSet(Vec<u32>);

impl MouseButtonSet {
    fn has_named(&self, name: &str) -> bool {
        LuaMouseButton::named(name).is_some_and(|wanted| self.0.iter().any(|&code| LuaMouseButton(code) == wanted))
    }
}

impl UserData for MouseButtonSet {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        add_set_fields(fields, MOUSE_BUTTON_NAMES, Self::has_named);
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "MouseButtonSet");
        add_set_methods(methods, "MouseButton", |this| this.0.iter().map(|&code| LuaMouseButton(code)).collect());
    }
}

impl UserData for Pointer {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("position: AnimatedOr<Point>", |_, this| this.position());
        fields.add_typed_field("buttons: MouseButtonSet # the buttons held now", |_, this| this.buttons());
        fields.add_typed_field("grabbed: boolean", |_, this| Ok(holds_exclusive_grab(&this.0)));
        fields.add_typed_field("seat: Seat?", |_, this| GlobalHazel::try_with(|hazel| Ok(hazel.compositor.seat_of_pointer(&this.0).map(LuaSeat))));
        fields.add_typed_field("cursor: Cursor", |_, this| Ok(Cursor(this.0.clone())));
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors_except_setters(methods, "Pointer", &[("position", set_position)]);
        add_text_metamethods(methods, |_, this| Ok(format!("Pointer({})", seat_name_or_none(|compositor| compositor.seat_of_pointer(&this.0)))));
        methods.add_typed_method("window_under(): Window?", |_, this, (): ()| {
            GlobalHazel::with(|hazel| hazel.compositor.window_under(this.0.current_location()).map(|window| LuaWindow::new(&window)))
        });
        methods.add_typed_method("press(button: MouseButton|integer)", |_, this, button: LuaMouseButton| this.send(&button, &[ButtonState::Pressed]));
        methods.add_typed_method("release(button: MouseButton|integer)", |_, this, button: LuaMouseButton| this.send(&button, &[ButtonState::Released]));
        methods.add_typed_method("click(button: MouseButton|integer) # a press and then a release", |_, this, button: LuaMouseButton| {
            this.send(&button, &[ButtonState::Pressed, ButtonState::Released])
        });

        methods.add_typed_method(
            "scroll(horizontal: number, vertical: number, source: PointerScrollSource?)",
            |_, this, (horizontal, vertical, source): (f64, f64, Option<String>)| {
                let scroll = match source.as_deref().unwrap_or("wheel") {
                    "wheel" => Scroll::wheel_notches(horizontal, vertical),
                    "finger" => Scroll::pixels(AxisSource::Finger, horizontal, vertical),
                    "continuous" => Scroll::pixels(AxisSource::Continuous, horizontal, vertical),
                    other => {
                        return Err(mlua::Error::external(format!("scroll source must be \"wheel\", \"finger\" or \"continuous\", got {other:?}")));
                    }
                };
                GlobalHazel::try_with(|hazel| {
                    let time = hazel.compositor.presentation_clock.now().as_millis();
                    hazel.send_scroll(&this.0, None, scroll, time).map_err(|error| mlua::Error::external(error.to_string()))?;
                    Ok(())
                })
            },
        );

        methods.add_typed_method(
            "gesture(kind: GestureKind, phase: GesturePhase, options: { fingers: integer?, delta: Point?, scale: number?, rotation: number?, cancelled: boolean? }?)",
            |_, this, (kind, phase, options): (String, String, Option<mlua::Table>)| {
                let gesture = parse_gesture(&kind, &phase, options)?;
                GlobalHazel::try_with(|hazel| {
                    let time = hazel.compositor.presentation_clock.now().as_millis();
                    hazel.send_gesture(&this.0, None, gesture, time).map_err(mlua::Error::external)
                })
            },
        );

        methods.add_typed_method("grab()", |_, this, (): ()| {
            GlobalHazel::try_with(|hazel| {
                hazel.grab_pointer_exclusively(&this.0);
                Ok(())
            })
        });

        methods.add_typed_method("ungrab()", |_, this, (): ()| {
            GlobalHazel::try_with(|hazel| {
                hazel.release_pointer_grab(&this.0);
                Ok(())
            })
        });
    }
}

#[derive(Clone)]
pub struct PointerButtonEvent {
    pub common: InputEventCommon,
    pub serial: Serial,
    pub utime: u64,
    pub button: u32,
    pub state: ButtonState,
    pub pointer: PointerHandle<Hazel>,
}

impl PointerButtonEvent {
    pub const EVENT_NAME: &str = "pointer_button";

    pub const fn button_event(&self) -> ButtonEvent {
        ButtonEvent { serial: self.serial, time: (self.utime / 1000) as u32, button: self.button, state: self.state }
    }
}

impl InputEvent for PointerButtonEvent {
    const TYPE_NAME: &'static str = "PointerButtonEvent";

    fn common(&self) -> &InputEventCommon {
        &self.common
    }

    fn summary(&self) -> String {
        format!("{} {}", press_state_name(self.state == ButtonState::Pressed), LuaMouseButton(self.button).text())
    }
}

impl UserData for PointerButtonEvent {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("button: MouseButton", |_, this| Ok(LuaMouseButton(this.button)));
        fields.add_typed_field("pressed: boolean", |_, this| Ok(this.state == ButtonState::Pressed));
        fields.add_typed_field("pointer: Pointer", |_, this| Ok(Pointer(this.pointer.clone())));
        add_input_event_fields(fields);
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_input_event_methods(methods);
    }
}

#[derive(Clone)]
pub struct PointerScrollEvent {
    pub common: InputEventCommon,
    pub scroll: Scroll,
    pub pointer: PointerHandle<Hazel>,
}

impl PointerScrollEvent {
    pub const EVENT_NAME: &str = "pointer_scroll";
}

impl InputEvent for PointerScrollEvent {
    const TYPE_NAME: &'static str = "PointerScrollEvent";

    fn common(&self) -> &InputEventCommon {
        &self.common
    }

    fn summary(&self) -> String {
        self.scroll.source_name().to_owned()
    }
}

impl UserData for PointerScrollEvent {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("delta: Point", |_, this| Ok(LuaPoint(Point::<f64, Logical>::from(this.scroll.pixel_amounts()))));
        fields.add_typed_field("source: PointerScrollSource", |_, this| Ok(this.scroll.source_name()));
        fields.add_typed_field("pointer: Pointer", |_, this| Ok(Pointer(this.pointer.clone())));
        add_input_event_fields(fields);
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_input_event_methods(methods);
    }
}

#[derive(Clone)]
pub struct PointerMoveEvent {
    pub common: InputEventCommon,
    pub delta: Point<f64, Logical>,
    pub delta_unaccel: Point<f64, Logical>,
    pub position: Point<f64, Logical>,
    pub output_position: Option<Point<f64, Logical>>,
    pub pointer: PointerHandle<Hazel>,
    pub utime: u64,
    pub serial: Serial,
}

impl PointerMoveEvent {
    pub const EVENT_NAME: &str = "pointer_move";

    const fn time_msec(&self) -> u32 {
        (self.utime / 1000) as u32
    }

    pub const fn motion(&self) -> MotionEvent {
        MotionEvent { location: self.position, serial: self.serial, time: self.time_msec() }
    }

    pub const fn relative_motion(&self) -> RelativeMotionEvent {
        RelativeMotionEvent { delta: self.delta, delta_unaccel: self.delta_unaccel, utime: self.utime }
    }
}

impl InputEvent for PointerMoveEvent {
    const TYPE_NAME: &'static str = "PointerMoveEvent";

    fn common(&self) -> &InputEventCommon {
        &self.common
    }

    fn summary(&self) -> String {
        format!("{}, {}", self.position.x, self.position.y)
    }
}

impl UserData for PointerMoveEvent {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("delta: Point", |_, this| Ok(LuaPoint(this.delta)));
        fields.add_typed_field("delta_unaccel: Point", |_, this| Ok(LuaPoint(this.delta_unaccel)));
        fields.add_typed_field("position: Point", |_, this| Ok(LuaPoint(this.position)));
        fields.add_typed_field("output_position: Point?", |_, this| Ok(this.output_position.map(LuaPoint)));
        fields.add_typed_field("pointer: Pointer", |_, this| Ok(Pointer(this.pointer.clone())));
        add_input_event_fields(fields);
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_input_event_methods(methods);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lua::collections::name_set::NameSet, pointer::lua::mouse_button::LuaMouseButtons};

    #[test]
    fn held_buttons_answer_by_value_by_name_and_as_a_set() {
        let lua = mlua::Lua::new();
        lua.globals().set("Button", LuaMouseButtons).unwrap();
        lua.globals().set("Set", NameSet::create_constructor(&lua).unwrap()).unwrap();
        lua.globals().set("held", MouseButtonSet(vec![0x111, 0x110])).unwrap();
        let (by_value, by_code, by_name, middle, listed, same): (bool, bool, bool, bool, String, bool) = lua
            .load(
                r#"return held:has(Button.Left), held:has(272), held.Right, held.Middle,
                table.concat((function() local t = {} for _, b in ipairs(held:to_list()) do t[#t + 1] = tostring(b) end return t end)(), ","),
                held == Set("Left", "Right")"#,
            )
            .eval()
            .unwrap();
        assert_eq!((by_value, by_code, by_name, middle, listed.as_str(), same), (true, true, true, false, "Right,Left", true));
    }
}
